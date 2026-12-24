#!/usr/bin/env python3
"""cx-cysr-js-1224 — 실제 Node 도구와 스타일을 돌리고, 브라우저·PPT 패키지만 대신한다."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
import wave

SKILLS = Path(__file__).resolve().parents[2] / "skills"
NODE = shutil.which("node")


@unittest.skipUnless(NODE, "node 없음 — 건너뜀")
class Tool(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.env = dict(os.environ, CYS_SKILL_DEPS=tmp.name, PPT_STYLES_DEPS=tmp.name)

    def module(self, name, code):
        p = self.root / "node_modules" / (name + ".js")
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(code, encoding="utf-8")

    def node(self, *args):
        return subprocess.run([NODE, *args], cwd=self.root, env=self.env, timeout=30,
                              capture_output=True, encoding="utf-8")


class Render(Tool):
    def setUp(self):
        super().setUp()
        self.module("playwright", """
const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAACXBIWXMAAAABAAAAAQBPJcTWAAAAFElEQVR4nGNkIBGwjGoY1TB8NQAAYgAAPn161xsAAAAASUVORK5CYII=", "base64");
const page = { on(){}, goto(){}, close(){}, screenshot: () => png,
               evaluate: f => String(f).includes("typeof window.seek") };
exports.chromium = { executablePath: () => process.execPath, launch: () => ({newPage: () => page, close(){}}) };
""")
        (self.root / "page.html").touch()
        self.tool = SKILLS / "motion-graphics-prompt/tools/seek_render.js"

    @unittest.skipUnless(shutil.which("ffmpeg") and shutil.which("ffprobe"), "ffmpeg·ffprobe 없음")
    def test_mp4(self):
        for seconds in (1, 3):
            with self.subTest(seconds=seconds):
                with wave.open(str(self.root / "in.wav"), "wb") as wav:
                    wav.setparams((1, 2, 48000, 0, "NONE", ""))
                    wav.writeframes(bytes(96000 * seconds))
                r = self.node(self.tool, "page.html", "--out", "out", "--duration", "2", "--audio", "in.wav")
                self.assertEqual(r.returncode, 0, r.stderr)
                streams = json.loads(subprocess.check_output([
                    "ffprobe", "-v", "error", "-show_entries", "stream=codec_type,duration",
                    "-of", "json", "out/out.mp4"], cwd=self.root))["streams"]
                self.assertCountEqual([s["codec_type"] for s in streams], ["video", "audio"])
                for s in streams:
                    self.assertAlmostEqual(float(s["duration"]), 2, delta=1/30, msg=r.stdout)

    def probe(self, value, *args):
        (self.root / "in.wav").touch()
        (self.root / "probe.js").write_text(r"""
require("child_process").execFileSync = (bin, args) => {
  if (bin === "ffmpeg") {
    if (args[0] !== "-version") require("fs").writeFileSync("args.json", JSON.stringify(args));
    return;
  }
  if (process.env.PROBE === "missing") throw Object.assign(Error("missing"), {code:"ENOENT"});
  return Buffer.from("16,16,10/1\r\n" + process.env.PROBE + "\r\n");
};
""", encoding="utf-8")
        self.env["PROBE"] = value
        return self.node("-r", "./probe.js", self.tool, "page.html", "--out", "out", "--fps", "10", *args)

    def test_duration_check(self):
        for value, code in (("1.900000", 0), ("2.100000", 0), ("1.89", 1), ("2.11", 1), ("N/A", 1)):
            with self.subTest(value=value):
                r = self.probe(value, "--duration", "2", "--audio", "in.wav")
                self.assertEqual(r.returncode, code, r.stdout + r.stderr)
                if code:
                    self.assertIn("길이", r.stderr)

    def test_no_probe(self):
        r = self.probe("missing", "--duration", "2", "--audio", "in.wav")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("못 쟀음", r.stdout + r.stderr)
        args = json.loads((self.root / "args.json").read_text(encoding="utf-8"))
        self.assertIn("apad", args)
        self.assertEqual(args[args.index("-t") + 1], "2")

    def test_silent_and_stills(self):
        self.assertEqual(self.probe("1", "--duration", "2").returncode, 0)
        self.assertEqual(self.probe("missing", "--duration", "2").returncode, 4)
        self.assertEqual(self.probe("missing", "--stills", "0").returncode, 0)
        self.assertTrue((self.root / "out/still-0s.png").is_file())


class Deck(Tool):
    def setUp(self):
        super().setUp()
        self.module("pptxgenjs", """
module.exports = class {
  slides = []; ShapeType = {}; charts = {};
  defineSlideMaster() {}
  addSlide() {
    const texts = [];
    this.slides.push(texts);
    return { addText: t => texts.push(Array.isArray(t) ? t.map(r => r.text).join("") : t),
             addImage(){}, addShape(){}, addChart(){} };
  }
  writeFile({fileName}) { require("fs").writeFileSync(fileName, JSON.stringify(this.slides)); }
};
""")
        self.module("jszip", "exports.loadAsync = data => ({files: {}, generateAsync: () => data});")
        self.module("react", "exports.createElement = () => null;")
        self.module("react-dom", "")
        self.module("react-dom/server", "exports.renderToStaticMarkup = () => '';")
        self.module("react-icons", "")
        self.module("react-icons/pi", "")
        self.module("sharp", "module.exports = buf => ({png: () => ({toBuffer: () => buf})});")

    def deck(self, style, slides, **extra):
        doc = dict(style=style, slides=slides, title="파일", author="", footer="", **extra)
        (self.root / "in.json").write_text(json.dumps(doc), encoding="utf-8")
        r = self.node(SKILLS / "ppt-styles/tools/make_deck.js", "in.json", "out.pptx")
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads((self.root / "out.pptx").read_text(encoding="utf-8")), r.stdout

    def test_fixed_questions(self):
        for style in ("youth-vivid", "memorial-quiet", "editorial-serif", "modern-minimal", "lime-dark"):
            with self.subTest(style=style):
                fields = dict(label="주제", lime="강조", after="끝") if style == "lime-dark" else dict(title="주제")
                pages, log = self.deck(style, [dict(kind="question", qs=["Q1", "Q2", "Q3"], **fields)])
                self.assertEqual(len(pages), 2, (pages, log))
                self.assertIn("SLIDES=2", log)
                self.assertIn("[경고] slides[0].qs: 3개", log)
                self.assertIn("빈 항목", log)
                self.assertIn("Q1", "".join(pages[0]))
                self.assertIn("Q2", pages[0])
                self.assertIn("Q3", "".join(pages[1]))
                if style == "lime-dark":
                    self.assertIn("Q1 강조끝", pages[0])
                marker = "(계속) Q3" if style in ("youth-vivid", "modern-minimal") else "주제 (계속)"
                self.assertIn(marker, "".join(pages[1]))
                self.assertNotIn("강조", "".join(pages[1]))
                self.assertNotIn("undefined", str(pages))

    def test_all_questions(self):
        for style, expected in {
            "church-navy-gold": ["주제", "?", "Q1Q2Q3"],
            "nature-green": ["주제", "", "Q1Q2Q3"],
        }.items():
            with self.subTest(style=style):
                pages, log = self.deck(style, [dict(kind="question", title="주제", qs=["Q1", "Q2", "Q3"])])
                self.assertEqual(pages, [expected])
                self.assertEqual(log, f"OK {style} 1장 → out.pptx\nSLIDES=1\n")

    def test_question_rows(self):
        for style, expected in {
            "warm-family": [["주제", "1", "Q1", "2", "Q2"], ["주제 (계속)", "3", "Q3"]],
            "solemn-ink": [["주제", "Q1", "Q2", ""], ["주제 (계속)", "Q3", ""]],
            "research-data": [["주제", "RQ1", "Q1", "RQ2", "Q2", ""], ["주제 (계속)", "RQ3", "Q3", ""]],
            "kids-bright": [["주제", "?", "Q1", "Q2"], ["주제 (계속)", "?", "Q3"]],
        }.items():
            with self.subTest(style=style):
                pages, log = self.deck(style, [dict(kind="question", title="주제", qs=["Q1", "Q2", "Q3"])])
                self.assertEqual(pages, expected)
                self.assertIn("SLIDES=2", log)
                self.assertIn("[경고] slides[0].qs: 3개", log)
                self.assertNotIn("빈 항목", log)

    def test_typos_and_cards(self):
        cards = [dict(head=str(i), lines=["본문"]) for i in range(4)]
        cards[-1]["haed"] = "오타"
        pages, log = self.deck("modern-minimal", [dict(kind="cards", title="제목", cards=cards),
                                dict(kind="question", qs=["Q1", "Q2"], tittle="오타")], footre="오타")
        self.assertEqual(len(pages), 3)
        self.assertIn("제목 (계속)", pages[1])
        for key in ("footre", "slides[0].cards[3].haed", "slides[1].tittle"):
            self.assertEqual(log.count(key), 1, log)
        self.assertEqual(log.count("[경고]"), 4, log)

    def test_chart_options(self):
        _, log = self.deck("research-data", [dict(kind="cards", chart=dict(max=10, format="0.0"))])
        self.assertNotIn("[경고]", log)


if __name__ == "__main__":
    unittest.main(verbosity=2)
