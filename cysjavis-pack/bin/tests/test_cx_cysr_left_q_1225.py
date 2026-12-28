#!/usr/bin/env python3
"""TICKET=cx-cysr-left-q-1225 — 열어 둔 상세창의 지시는 걸어가다 만난 다른 직원에게 가지 않는다(모의 전송만)."""
import sys
import unittest

sys.dont_write_bytecode = True
import test_cx_cysr_fix_m1_1225 as m1
import test_cx_cysr_office_1224 as office

SEND = office.section("function setPanelStatus(", "// ---------- D6 카페")
PANEL = m1.WALK.replace("panelSending=new Set(), ", "").replace("setPanelStatus=()=>{}, ", "").replace(
    "\nopenPanel(key);\n", SEND + "\nopenPanel(key);\n")
assert PANEL.count(SEND) == 1


@unittest.skipUnless(office.NODE, "node 필요")
class Panel(unittest.TestCase):
    js = office.Office.js

    def test_panel_target_stays(self):
        self.js(PANEL + """
const text=el('p-text');
for (const draft of ['A 에게 줄 지시','']){           // 다 쓴 뒤에 걸어가도, 걸어간 뒤에 써도
  pos.x=0; openPanel(key); text.value=draft; owner.manual=true;
  pos.x=5; proximityTick(); assert.equal(talkKey,b);
  text.value='A 에게 줄 지시'; sent.length=0;
  await el('p-send').onclick();
  assert.deepEqual(sent.map(s=>s.key),[key]);
  pos.x=20; proximityTick();
}
""")

    def test_closed_panel_follows(self):
        self.js(PANEL + """
panel.style.display='none'; owner.manual=true; pos.x=5; proximityTick();
input.value='가까운 직원에게'; await enter(input);
assert.deepEqual(sent.map(s=>s.key),[b]);
""")


if __name__ == "__main__":
    unittest.main()
