#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-k2-1225 — 임시 복원 이벤트 → 브리지 → 실제 작업 카드와 티커."""
import json
import os
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
import test_cx_cysr_fix_i1_1225 as restore
import test_cx_cysr_office_1224 as office

section = office.section
TICKER = section("function labelOf(", "// ---------- 직원 디테일") + section(
    "function handleFx(", "// #7 실패 카드") + section("const tickRows =", "function refreshStats(") + """
const rows=tickRows.children;
tickRows.prepend = row=>{
  row.remove=()=>rows.splice(rows.indexOf(row),1);
  rows.unshift(row);
};
Object.defineProperty(tickRows,'lastChild',{get:()=>rows.at(-1)});
"""


def frame(line, **kwargs):
    with tempfile.TemporaryDirectory() as root, patch.dict(os.environ, LOCALAPPDATA=root):
        restore.loop(root, [line], **kwargs)
        hud = restore.load("javis_hud_bridge")
        events, _ = hud.tail_spool(hud.EVT_SPOOL_PATH, 0)
        event, = [e for e in events if e["type"] == "run.failed"]
        card, = hud.route_spool(event, hud.World(), hud.Coalescer())[0]
        return card


@unittest.skipUnless(office.NODE, "node 필요")
class RestoreTicker(unittest.TestCase):
    def show(self, card, script):
        office.Office.js(self, TICKER + "const card=" + json.dumps(card) + ";\n" + script)

    def test_unknown(self):
        self.show(frame("· worker: agent 미상 — 건너뜀", agent=""), """
document.hidden=true;
handleFx(card);
assert.match(rows[0].textContent,/worker.*surface:7.*원래 프로그램.*직접 실행해 등록/);
assert.ok(!rows[0].textContent.includes('null'));
assert.equal(rows[0].title,card.summary);
assert.equal(rows[0].className,'row alert');
""")

    def test_queue(self):
        self.show(frame(restore.REFUSED), """
handleFx(card);
assert.match(rows[0].textContent,/worker.*surface:7.*큐 보존.*남은 글.*확인.*보관/);
assert.match(rows[0].title,/원래 계정.*직접 재개/);
""")

    def test_multiple_roles(self):
        self.show(frame(restore.LEASE + "\n" + restore.RETURN, pair=True), """
handleFx(card);
assert.equal(rows[0].title,card.summary);
assert.match(rows[0].title,/master 창 .*다시 복원/);
assert.match(rows[0].title,/worker 창 .*surface:7.*account-B.*직접 실행해 등록/);
""")

    def test_repeat_and_full_text(self):
        self.show(dict(kind="runcard", phase="failed", task="좌석 복원"), r"""
const a={...card,summary:'<b>worker</b> 창 (surface:7) — 직접 등록 '+ '글'.repeat(300)};
const b={...a,summary:a.summary+'변경'};
handleFx(a); addTick('다른 소식',0); handleFx(b);
for(let i=0;i<20;i++) handleFx(a);
assert.equal(rows.length,3);
assert.ok(rows.some(r=>r.textContent.endsWith('다른 소식')));
assert.ok(rows.some(r=>r.title===b.summary));
const row=rows.find(r=>r.title===a.summary);
assert.match(row.textContent,/<b>worker<\/b>.*surface:7.*직접 등록/);
assert.ok(row.textContent.length<150);
for(let i=0;i<11;i++) addTick('소식',0);
handleFx(a); assert.equal(rows[0].title,a.summary);
""")

    def test_other_cards(self):
        self.show(dict(kind="runcard", phase="failed", key="k", task="좌석 복원"), """
for(const summary of [undefined,null,'   ',{}]) {
  handleFx({...card,summary});
  assert.ok(rows[0].textContent.endsWith('✗ k 작업 실패 · 좌석 복원'));
}
handleFx({...card,task:'다른 일',summary:'내부 메모'});
assert.ok(rows[0].textContent.endsWith('✗ k 작업 실패 · 다른 일'));
handleFx({...card,phase:'succeeded',summary:'내부 메모'});
assert.ok(rows[0].textContent.endsWith('✓ k 작업 완료 · 좌석 복원'));
assert.ok(rows.every(r=>!r.title));
""")


if __name__ == "__main__":
    unittest.main()
