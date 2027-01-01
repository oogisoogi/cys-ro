// TICKET=cysr1133-c-0101 P8 — 처음 쓰는 사람이 보는 글에 「데몬」 이 없다(화면의 말 = 「엔진」 · 상단바 「엔진 v1.1.33」 과 같은 낱말).
// 주석은 걷고 본다(Bun 의 변환기가 주석을 지운다) — 낱말을 하나하나 세는 목록 대신 모든 파일을 훑어, 새 글이 다시 들어와도 걸린다.
import { expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";

// 이 저장소의 타입 검사에는 Bun 전역과 readdirSync 의 recursive 가 없다.
declare const Bun: { Transpiler: new (o: { loader: string }) => { transformSync(s: string): string } };
const tree = readdirSync as unknown as (dir: string, o: { recursive: true }) => string[];
const SRC = new URL("./", import.meta.url).pathname;
// 화면에 내면 안 되는 낱말의 목록 자체(글이 아니라 거르개).
const FILTER = { file: "restorebrief.ts", line: '"데몬",' };

test("화면 코드의 글에 「데몬」 0 · 훑는 눈이 살아 있다", () => {
  const tr = new Bun.Transpiler({ loader: "ts" });
  const words = (src: string) => tr.transformSync(src).split("\n").map((l) => l.trim()).filter((l) => l.includes("데몬"));
  expect(words("// 데몬\nexport const a = '데몬'; /* 데몬 */").length).toBe(1);
  const files = tree(SRC, { recursive: true }).map((f) => f.replace(/\\/g, "/")).filter((f) => f.endsWith(".ts") && !f.includes(".test."));
  expect(files.length).toBeGreaterThan(50);
  const hits = files.flatMap((f) => words(readFileSync(SRC + f, "utf8")).map((l) => `${f}: ${l.slice(0, 160)}`));
  expect(hits).toEqual([`${FILTER.file}: ${FILTER.line}`]);
});

test("첫 화면(index.html)의 글과 도움말에 「데몬」 0", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8").replace(/<!--[\s\S]*?-->/g, "");
  expect(html.split("\n").filter((l) => l.includes("데몬")).map((l) => l.trim().slice(0, 160))).toEqual([]);
});
