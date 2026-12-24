#!/usr/bin/env python3
"""cx-cysr-fix-b2-1224 — 장부·시계·가짜 데몬과 실제 스타일의 도형 좌표."""
import io
import json
import os
import subprocess
import sys
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
from test_radio import Lane, R
import test_dept_create_progress as progress
import test_dept_request as requests
import test_cx_cysr_js_1224 as js
import javis_resource_gate as gate


class Watch(unittest.TestCase):
    def watch(self, grade, steps):
        with Lane() as lane:
            self.assertEqual(lane.open()[0], 0)
            self.assertEqual(lane.send(grade=grade, text="held-123")[0], 0)
            lane.pause_on()
            clock = [R._now()]
            seen = []
            actions = iter(steps)

            def tick(_):
                seen.append(out.getvalue().count("held-123"))
                step = next(actions)
                if step == "resume":
                    lane.pause_off()
                elif isinstance(step, int):
                    clock[0] += step
                else:
                    self.assertEqual(lane.run([*step, "--ticket", "T1"])[0], 0)

            with patch.object(R.time, "sleep", side_effect=tick), patch.object(R, "_now", lambda: clock[0]), \
                    patch.object(R, "verify_rotation", wraps=R.verify_rotation) as verify, \
                    redirect_stdout(io.StringIO()) as out:
                rc = R.main(["wait", "--ticket", "T1", "--node", "w2", "--max-polls", str(len(steps) + 1)])
            self.assertEqual(rc, 0)
            return seen + [out.getvalue().count("held-123")], verify.call_count

    def test_fenced_release(self):
        seen, _ = self.watch("NORMAL", ["resume", ["fence", "--target", "w2", "--seq", "0"],
                                       ["resume-release"], ["unfence", "--target", "w2"], 1])
        self.assertEqual(seen, [0, 0, 0, 0, 1, 1])

    def test_both_ledgers(self):
        with Lane() as lane:
            lane.open()
            lane.send()
            for ledger in (R.pause_ledger, R.fence_ledger):
                R._jsonl_append(ledger("T1", "w2"), {"seq": 1})
            for kind, expected in (("fence", 0), ("pause", 1)):
                R.release_quarantine("T1", "w2", kind)
                self.assertEqual(len(R.surfaceable_records("T1", "w2", 0, lane.recs(), {})), expected)
            active = {"fences": {"w2": {"fence_seq": 0}}}
            self.assertEqual(R.surfaceable_records("T1", "w2", 0, lane.recs(), active), [])

    def test_fyi(self):
        seen, reads = self.watch("FYI", ["resume", ["resume-release"], 1799, 2, 1])
        self.assertEqual(seen, [0, 0, 0, 0, 1, 1])
        self.assertEqual(reads, 4)  # 최초·정지 해제·방류·만료만 재통독


@unittest.skipUnless(js.NODE, "node 없음")
class Questions(unittest.TestCase):
    def test_bounds(self):
        deck = js.Deck()
        self.addCleanup(deck.doCleanups)
        deck.setUp()
        deck.module("pptxgenjs", """
module.exports = class {
  slides = []; ShapeType = {};
  defineSlideMaster() {}
  addSlide() {
    const shapes = [];
    this.slides.push(shapes);
    return {addText: (text, o) => shapes.push({...o, text}),
            addShape: (_, o) => shapes.push(o)};
  }
  writeFile({fileName}) { require("fs").writeFileSync(fileName, JSON.stringify(this.slides)); }
};
""")
        qs = ["Q1", "Q2", "Q3", "Q4"]
        for style in ("warm-family", "research-data", "solemn-ink", "kids-bright"):
            with self.subTest(style=style):
                pages, _ = deck.deck(style, [dict(kind="question", title="주제", qs=qs)])
                texts = []
                for page in pages:
                    bottom = min([o["y"] for o in page if o.get("objectName") in ("band", "note")] + [5.625])
                    for o in page:
                        if "placeholder" in o:
                            continue
                        self.assertGreaterEqual(min(o["x"], o["y"]), 0)
                        self.assertLessEqual(o["x"] + o["w"], 10)
                        self.assertLessEqual(o["y"] + o["h"], 5.625, o["objectName"])
                        if o["objectName"] == "question":
                            self.assertLessEqual(o["y"] + o["h"], bottom)
                            texts.append(o["text"])
                self.assertEqual(texts, qs)
                self.assertEqual(len(pages), 2)


def stale():
    return {"old-%d" % n: {"socket": r"\\.\pipe\cys-dept-old-%d" % n} for n in range(12)}


class Request(requests.Base):
    def slow_gate(self, mib):
        os.environ.pop("CYS_DEPT_GATE_OVERRIDE", None)
        Path(os.environ["CYS_DEPTS_JSON"]).write_text(json.dumps({"depts": stale()}))
        sockets = gate._dept_sockets(windows=True)
        self.elapsed = 0
        run = subprocess.run

        def delayed(argv, **kw):
            if argv[:2] == ["cys", "status"] and "--socket" in argv:
                self.elapsed += kw["timeout"]
                raise subprocess.TimeoutExpired(argv, kw["timeout"])
            if len(argv) > 1 and argv[1].endswith("javis_resource_gate.py"):
                with patch.object(gate, "_dept_sockets", return_value=sockets), \
                        patch.object(gate, "_socket_listening", return_value=True):
                    gate._dept_roster()
                raise subprocess.TimeoutExpired(argv, kw["timeout"])
            return run(argv, **kw)

        for mock in (patch.object(gate, "_available_mib", return_value=mib),
                     patch.object(subprocess, "run", side_effect=delayed)):
            mock.start()
            self.addCleanup(mock.stop)

    def test_propose(self):
        self.slow_gate(100)
        rc, doc = self.propose()
        self.assertEqual((rc, doc.get("reason"), self.elapsed), (5, "resource", 0))

    def test_create(self):
        rid = self.proposed_confirmed()
        self.slow_gate(100)
        self.tick()
        self.assertEqual((self.req(rid).get("fail_reason"), self.elapsed), ("resource", 0))
        self.assertFalse(Path(self.home, "fake-cys-dept.log").exists())

    def test_no_module(self):
        self.slow_gate(None)
        with patch.dict(sys.modules, javis_resource_gate=None):
            doc = self.m.resource_check()
        self.assertEqual(doc["verdict"], "unknown")
        self.assertIn("available_mib", doc.get("measured", {}))
        self.assertIsNone(doc["measured"]["available_mib"])

    def test_timeout(self):
        self.slow_gate(None)
        rc, doc = self.propose()
        self.assertEqual((rc, self.elapsed), (0, 60))
        self.assertIn("못 쟀음", doc["card"])


class Direct(unittest.TestCase):
    def launch(self, mib, *args, restore=False):
        sb = progress.Sandbox(CYS_NO_AUTOSTART="1")
        self.addCleanup(sb.cleanup)
        sb.seed_catalog("k", "m")
        if restore:
            sb.seed_entry("dept-1", "m", age=600)
        elif mib == 100:
            sb.write_reg(stale())
        # 실제 셸과 같은 폴더의 게이트를 불러오되 OS 계측만 바꾼다.
        script = Path(sb.tmp, "cys-dept")
        script.write_bytes(Path(progress.DEPT).read_bytes())
        if mib != "missing":
            Path(sb.tmp, "javis_resource_gate.py").write_text(
                Path(gate.__file__).read_text(encoding="utf-8") + "\n_available_mib = lambda: %r\n" % mib,
                encoding="utf-8")
        with patch.object(progress, "DEPT", str(script)):
            rc, out, err = sb.run(*args, timeout=30)
        return sb, rc, out, err

    def test_low(self):
        for args in (("allocate",), ("create", "k"), ("launch", "dept-1")):
            with self.subTest(args=args):
                sb, rc, out, err = self.launch(100, *args)
                self.assertFalse(sb.spawned("dept-1"), err)
                self.assertEqual(rc, 8)
                self.assertIn("100MiB", err)
                self.assertEqual(sb.read_reg(), stale())
                self.assertFalse(Path(sb.home, ".cys", "pack-dept-dept-1").exists())

    def test_first_and_restore(self):
        for mib, args in ((256, ("allocate",)), (100, ("launch", "dept-1")), (100, ("create", "k"))):
            with self.subTest(args=args):
                sb, rc, _, err = self.launch(mib, *args, restore=mib == 100)
                self.assertEqual(rc, 0, err)
                self.assertTrue(sb.spawned("dept-1"))

    def test_unavailable(self):
        for mib in (None, "missing"):
            with self.subTest(mib=mib):
                sb, rc, out, err = self.launch(mib, "allocate")
                self.assertEqual((rc, out.strip()), (0, "dept-1"), err)
                self.assertIn("못 쟀음", err)


if __name__ == "__main__":
    unittest.main()
