#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""cx-cysr-office-1224 — 실제 브리지 상태와 office3d의 함수·리스너를 소켓 없이 시험."""
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

BIN = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(BIN))
import javis_hud_bridge as HB  # noqa: E402

HTML = (BIN.parent / "web" / "office3d.html").read_text(encoding="utf-8")
NODE = shutil.which("node")


def section(start, stop):
    i = HTML.index(start)
    return HTML[i:HTML.index(stop, i)]


DOM = r"""
const assert = require('node:assert/strict');
const elements = {}, nodes = new Map(), dbg = null, ticks = [], chats = [];
const addTick = text=>ticks.push(text), addChat = (...args)=>chats.push(args);
function element(tag){
  return {tag, style:{}, children:[], value:'',
    addEventListener(k, fn){ this[k] = fn; },
    set innerHTML(v){ assert.fail('HTML 파싱: '+v); },
    set textContent(v){ this.children = [String(v)]; },
    get textContent(){ return this.children.map(c=>c.textContent ?? c).join(''); },
    append(...a){ this.children.push(...a); },
    appendChild(c){ this.append(c); return c; }};
}
const el = id=>elements[id] ??= element(id);
const document = {getElementById:el, createElement:element, hidden:false};
const key='main@surface:1', labelOf=k=>k, PRESENCE_KO={};
let selected=key, pendingCmd=null, talkKey=null;
const lateFrames=new Set();
const enter = (target, extra={})=>target.keydown({target,key:'Enter',stopPropagation(){},...extra});
const flush = ()=>new Promise(resolve=>setImmediate(resolve));
"""

CHAT = """
let HUD_TOKEN='enabled', owner={busy:false, pr:{grp:{position:{}}}};
const ELEV={}, ownerHome={clone(){}}, THREE={Vector3:class {}};
nodes.set(key,{group:{position:{}}});
const input=el('chat-input'), sent=[];
let result=true;
async function fetch(url,opts){
  assert.equal(url,'/command'); sent.push(JSON.parse(opts.body));
  if (result===null) throw Error('offline');
  return {json:async()=>({ok:result})};
}
""" + section("function ownerDeliver(", "// ---------- 오너 직접") + section(
    "async function postCommand(", "// ---------- 클릭 선택") + section(
    "document.getElementById('chat-input').addEventListener", "async function peekSelected")


@unittest.skipUnless(NODE, "node 필요")
class Office(unittest.TestCase):
    def js(self, script):
        r = subprocess.run([NODE, "-"], input=DOM + "\n(async()=>{\n" + script +
                           "\n})().catch(e=>{console.error(e);process.exitCode=1});",
                           capture_output=True, encoding="utf-8", timeout=10)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_t2_panel(self):
        self.js(section("function fillPanel(", "function closePanel(") + """
const s='<b>글</b>', meta=el('p-meta');
fillPanel({data:{key,role:s,task:s,agent:s,presence:s,presence_conf:s,flags:[s]}});
assert.equal(meta.textContent.split(s).length,6);
assert.deepEqual(meta.children.filter(c=>c.tag).map(c=>c.tag),['br','br']);
fillPanel({data:{key}});
assert.ok(!meta.textContent.includes(s));
""")

    def test_t2_shop(self):
        self.js(section("const shopEl =", "function closeShop(") + """
const s='<b>설명</b>', desc=el('shop-desc');
openShop({name:s,desc:s,accounts:[s]});
assert.equal(desc.textContent,s+'가용 계정: '+s);
assert.equal(desc.children.at(-1).tag,'span');
openShop({kind:'latte',desc:'한 잔'});
assert.equal(desc.textContent,'한 잔');
""")

    def test_t1_immediate_once(self):
        self.js(CHAT + """
input.value='지시'; enter(input);
assert.deepEqual(sent,[{key,text:'지시'}]);
owner={plan:[],busy:false,pr:{grp:{position:{}}}}; selected=null;
await flush();
assert.equal(sent.length,1);
assert.equal(input.value,'');
assert.ok(chats.some(c=>c[0]==='o'));
assert.ok(owner.plan.some(p=>p.t==='say') && !owner.plan.some(p=>p.t==='post'));
input.value='반복'; enter(input,{repeat:true}); assert.equal(sent.length,1);
owner.busy=true; selected=key; input.value='둘'; enter(input); await flush();
assert.equal(sent.length,2);
assert.ok(!owner.plan.some(p=>p.t==='post'));
""")

    def test_t1_failure(self):
        self.js(CHAT + """
result=false; input.value='  거절  '; enter(input); await flush();
assert.equal(input.value,'  거절  ');
assert.ok(chats.some(c=>c[0]==='sy' && c[2].includes('실패')));
assert.ok(!chats.some(c=>c[0]==='o'));
result=null; input.value='원문'; enter(input); input.value='다음'; await flush();
assert.equal(input.value,'다음');
assert.ok(chats.some(c=>c[0]==='sy' && c[2].includes('원문')));
HUD_TOKEN='__disabled'; enter(input); assert.equal(sent.length,2);
""")

    def test_t6_composition(self):
        self.js(CHAT + """
const talkInput=el('t-input'); let calls=0; function talkSend(){calls++}
""" + section("talkInput.addEventListener('keydown'", "document.getElementById('t-send')") + """
input.value='한';
for (const extra of [{isComposing:true},{keyCode:229}]){
  enter(talkInput,extra); enter(input,extra);
}
assert.equal(calls,0); assert.equal(input.value,'한'); assert.equal(sent.length,0);
enter(talkInput); enter(input); assert.equal(calls,1); assert.equal(sent.length,1);
""")

    def test_t3_hidden(self):
        self.js("""
let drawing=0, confirmed=0, announcements=0;
const draw=()=>drawing++, pop=draw, burst=draw, fxRipple=draw, arcDoc=draw,
  linkBump=draw, directorCut=draw, announce=()=>announcements++, weatherBump=draw, spawnGhost=draw,
  gatherReview=draw, flashFailCard=draw, updateProgress=draw, drawBillboard=draw,
  dogTransitTo=draw, SERVER_Y=0, dog={}, TOOL_ICON={}, ROLE_COLOR={}, lobbyAnchor={},
  setPanelStatus=()=>confirmed++;
nodes.set(key,{data:{role:'r'},anim:{},group:{position:{}},set:{mug:{}}});
""" + section("function fxTool(", "function arcDoc(") + section(
            "function handleFx(", "// #7 실패 카드") + section(
            "const VERDICT_COL", "function gatherReview(") + section(
            "function fxDog(", "async function postCommand(") + """
document.hidden=true; pendingCmd={key};
for (let i=0;i<100;i++){
  handleFx({kind:'tool',phase:'pre',tool:'Task',key});
  handleFx({kind:'tool',phase:'post',tool:'Read',key,ok:true});
  handleFx({kind:'doc',to:key}); handleFx({kind:'queue',to:key});
  handleFx({kind:'bell'}); handleFx({kind:'alert',key});
  handleFx({kind:'runcard',phase:'failed',key}); handleFx({kind:'progress',key,pct:40});
  handleFx({kind:'verdict',reviewer:'r'}); fxDog({kind:'kill'});
}
assert.equal(drawing,0); assert.equal(confirmed,1);
assert.equal(announcements,100);
assert.ok(ticks.some(t=>t.includes('Read')) && ticks.some(t=>t.includes('배달')));
document.hidden=false; handleFx({kind:'tool',phase:'post',ok:true,key});
assert.equal(drawing,2);
""")

    def test_t5_exit(self):
        self.js("""
let lastWorld=null; const urls=[], worlds=[], buildWorld=w=>worlds.push(w);
let ok=true;
async function fetch(url){ urls.push(url); return {ok,json:async()=>({seq:8})}; }
""" + section("async function fetchWorld(", "function connect(") + section(
            "const replay =", "// ---------- 티커") + """
replay.loaded=true;
tlSlider.value=500; await tlSlider.input(); tlSlider.value=1000; await tlSlider.input();
await flush(); assert.deepEqual(urls,['/world']); assert.equal(worlds[0].seq,8);
tlSlider.value=990; await tlSlider.input(); replayTick(5); await flush();
assert.equal(replay.mode,false); assert.deepEqual(urls,['/world','/world']);
ok=false; replay.mode=true; exitReplay(); await flush();
assert.equal(worlds.length,2); assert.equal(ticks.length,1); assert.equal(replay.mode,false);
ok=true; replay.mode=true; exitReplay(); lastWorld={seq:9}; await flush();
assert.equal(worlds.length,2);
""")

    def test_t5_late_history(self):
        self.js("""
let finish;
const fetch=()=>new Promise(resolve=>finish=resolve), fetchWorld=()=>{};
""" + section("const replay =", "// ---------- 티커") + """
tlSlider.value=330; const pending=tlSlider.input();
tlSlider.value=1000; await tlSlider.input();
finish({json:async()=>({events:[]})}); await pending;
assert.equal(replay.mode,false);
""")

    def test_t4_labels(self):
        self.js("""
const children=[], disposed=[], group={position:{copy(){}},rotation:{},
  add(o){children.push(o)}, remove(o){children.splice(children.indexOf(o),1)},
  traverse(fn){children.forEach(fn)}};
const makeDeskSet=()=>({grp:group}), worldGroup={add(){}}, batterySprite=()=>textSprite('bat');
function textSprite(text){return {text,userData:{},position:{set(){}},
  material:{map:{dispose(){disposed.push(text)}},dispose(){disposed.push(text)}}}}
const applyNodeFlags=()=>{}, updateDetails=()=>{}, refreshStats=()=>{}, fillPanel=()=>{};
let taskTipKey=null; const hideTaskTip=()=>{}, showTaskTip=()=>{};
""" + section("function addNode(", "function applyNodeFlags(") + section(
            "function patchNode(", "function labelOf(") + """
const n={key,role:'a',task:'옛글'};
addNode(n,'d',{},0); patchNode(key,{key,role:'b',task:'새글'});
assert.deepEqual(children.map(c=>c.text).sort(),['b','bat','새글']);
assert.ok(children.every(c=>c.userData.nodeKey===key));
assert.equal(n.task,'새글','배치 섞기용 자료');
patchNode(key,{key,role:'b',task:''}); patchNode(key,{key,role:'b',task:'추가'});
assert.deepEqual(children.map(c=>c.text).sort(),['b','bat','추가']);
assert.deepEqual(disposed.sort(),['a','a','새글','새글','옛글','옛글'].sort());
""")

    def test_t4_top(self):
        self.js("""
let draws=0; const worldMeta={}, refreshStats=()=>{}, drawBillboard=()=>draws++, lastWorld={daemon:{paused:false}};
""" + section("function handlePatchTop(", "function buildWorld(") + """
handlePatchTop({field:'todo',value:{r:{done:1,total:2}}});
assert.equal(draws,1); assert.equal(lastWorld.todo.r.done,1);
for (const paused of [true,false]){
  handlePatchTop({field:'daemon',value:{paused}});
  assert.equal(el('paused').style.display,paused?'block':'none');
}
""")


class Bridge(unittest.TestCase):
    def test_t4_partial_status(self):
        w = HB.World()
        w.merge_fleet(None, {'paused': True})
        w.merge_fleet(None, {'daemon': {'version': '1'}})
        self.assertTrue(w.snapshot()['daemon']['paused'])
        self.assertEqual(w.merge_fleet(None, None), ([], False))

    def test_t4_pause(self):
        w = HB.World()
        w.merge_fleet(None, {'daemon': {'version': '1'}, 'paused': False})
        for paused in (True, False):
            patches, structural = w.merge_fleet(None, {'paused': paused})
            self.assertFalse(structural)
            self.assertEqual(patches, [{'t': 'patch_top', 'field': 'daemon',
                                        'value': {'version': '1', 'paused': paused}}])

    def test_t4_poll(self):
        w = HB.World()
        path = '/x/WORKER_TODO.md'
        self.assertEqual(w.merge_fleet(None, None), ([], False))
        w.merge_fleet(None, {'paused': False, 'todo': {path: {'done': 0, 'total': 2}}})
        w.apply_todo(path, 1, 2)
        patches, structural = w.merge_fleet(None, {'paused': True})
        self.assertFalse(structural)
        top = {p['field']: p['value'] for p in patches if p['t'] == 'patch_top'}
        self.assertEqual(top.get('todo'), w.snapshot()['todo'])
        self.assertTrue(top['daemon']['paused'])
        self.assertEqual(w.merge_fleet(None, {'todo': {path: None}}), ([], False))
        self.assertEqual(w.snapshot()['todo']['worker']['done'], 1)
        self.assertEqual(w.merge_fleet(None, None), ([], False))
        self.assertEqual(w.merge_fleet(None, {'paused': True, 'todo': {
            path: {'done': 1, 'total': 2, 'age_secs': 20}}}), ([], False))
        w.apply_todo(path, 2, 2)
        self.assertEqual(top['todo']['worker']['done'], 1)
        self.assertEqual(w.merge_fleet(None, None)[0][0]['value']['worker']['done'], 2)


if __name__ == "__main__":
    unittest.main()
