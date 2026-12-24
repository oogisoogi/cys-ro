#!/usr/bin/env python3
"""cx-cysr-left-d2-1224 — 빠진 소리·글·모아보기를 성공으로만 알리지 않는다."""
import json
import sys
import unittest

sys.dont_write_bytecode = True
import test_cx_cysr_js_1224 as js


@unittest.skipUnless(js.NODE, "node 없음")
class Render(unittest.TestCase):
    def setUp(self):
        self.render = js.Render()
        self.addCleanup(self.render.doCleanups)
        self.render.setUp()

    def check_bad(self, *args):
        r = self.render.probe("1", "--duration", "1", *args)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn(args[0], r.stderr)
        self.assertFalse((self.render.root / "out").exists())

    def test_audio_typo(self):
        self.check_bad("--audoi", "in.wav")

    def test_audio_missing(self):
        for tail in ((), ("",), ("--width", "640")):
            with self.subTest(tail=tail):
                self.check_bad("--audio", *tail)

    def test_same_time(self):
        r = self.render.probe("missing", "--stills", "1,1.0,1.5")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(r.stdout.count("still-1s.png sha="), 1, r.stdout)
        self.assertEqual(r.stdout.count("새페이지=OK"), 2)
        self.assertIn("중복", r.stdout + r.stderr)
        self.assertCountEqual([p.name for p in (self.render.root / "out").glob("*.png")],
                              ["still-1s.png", "still-1_5s.png"])


@unittest.skipUnless(js.NODE, "node 없음")
class Deck(unittest.TestCase):
    def setUp(self):
        self.tool = js.Deck()
        self.addCleanup(self.tool.doCleanups)
        self.tool.setUp()

    def test_card_text(self):
        pages, log = self.tool.deck("modern-minimal", [
            dict(kind="title", fields=["가", "나", "다"]),
            dict(kind="cards", cards=[dict(head="제목", lines=["기존"]), "문자열 본문"])])
        self.assertEqual(pages[0][-3:], ["가", "나", "다"])
        self.assertNotIn("fields", log)
        self.assertEqual(pages[1], ["", "1", "제목", "기존", "2", "", "문자열 본문"])

    def test_question_title(self):
        for style in ("youth-vivid", "modern-minimal"):
            with self.subTest(style=style):
                pages, _ = self.tool.deck(style, [dict(kind="question", title="토론", qs=["첫", "둘", "셋"]),
                                                  dict(kind="question", qs=["A", "B"])])
                self.assertEqual(len(pages), 3)
                for page in pages[:2]:
                    self.assertIn("토론", page)
                self.assertIn("(계속) 셋", pages[1])
                self.assertEqual(pages[2], ["QUESTION", "A", "B"] if style == "youth-vivid" else ["A", "B"])

    def check_pair(self, style, kind, key):
        pages, log = self.tool.deck(style, [dict(kind=kind, **{key: [["가", "나"], ["다", "라", "마"]]})])
        for value in "가나다라":
            self.assertIn(value, pages[0])
        self.assertNotIn(f"{key}[0]", log)
        self.assertIn(f"[경고] slides[0].{key}[1]", log)
        self.assertIn("2개", log)

    def test_fields(self):
        for style in ("solemn-ink", "research-data"):
            with self.subTest(style=style):
                self.check_pair(style, "title", "fields")

    def test_stats(self):
        self.check_pair("research-data", "cards", "stats")

    def test_footer(self):
        self.tool.module("pptxgenjs", """
module.exports = class {
  masters = {}; pages = []; ShapeType = {};
  defineSlideMaster(m) { this.masters[m.title] = m.objects.filter(o => o.text).map(o => o.text.text); }
  addSlide({masterName}) {
    this.pages.push(this.masters[masterName]);
    return {addText(){}, addShape(){}, addImage(){}};
  }
  writeFile({fileName}) { require("fs").writeFileSync(fileName, JSON.stringify(this.pages)); }
};
""")
        for style in ("youth-vivid", "memorial-quiet", "kids-bright"):
            for footer in ("출처", ""):
                with self.subTest(style=style, footer=footer):
                    doc = dict(style=style, footer=footer, slides=[dict(kind=k) for k in ("title", "cards", "question")])
                    (self.tool.root / "in.json").write_text(json.dumps(doc), encoding="utf-8")
                    r = self.tool.node(js.SKILLS / "ppt-styles/tools/make_deck.js", "in.json", "out.pptx")
                    self.assertEqual(r.returncode, 0, r.stderr)
                    pages = json.loads((self.tool.root / "out.pptx").read_text(encoding="utf-8"))
                    self.assertEqual(pages, [[], [footer], [footer]] if footer else [[], [], []])

    def test_sheet(self):
        self.tool.module("sharp", """
module.exports = () => ({
  resize(){return this}, composite(){return this}, png(){return this}, toBuffer(){return Buffer.alloc(0)},
  toFile(file){require("fs").writeFileSync(file, "")}
});
""")
        (self.tool.root / "youth-vivid.pptx").touch()
        for style, count in (("solemn-ink", 2), ("modern-minimal", 3), ("kids-bright", 4)):
            for i in range(1, count + 1):
                (self.tool.root / f"{style}-{i}.png").touch()
        r = self.tool.node(js.SKILLS / "ppt-styles/tools/sheet.js", ".")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("sheets 1", r.stdout)
        self.assertCountEqual([p.name for p in self.tool.root.glob("sheet-*.png")],
                              ["sheet-modern-minimal.png", "sheet-all.png"])
        log = r.stdout + r.stderr
        self.assertIn("youth-vivid", log)
        self.assertIn("solemn-ink", log)
        self.assertIn("kids-bright", log)
        self.assertEqual(log.count("[경고]"), 3, log)


if __name__ == "__main__":
    unittest.main(verbosity=2)
