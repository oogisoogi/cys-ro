// TICKET=cx-cysr-fix-s1-1225
import { expect, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";

const read = (path: string): string => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const domain = "cysinsight.com";

// 파일과 줄 전체를 맞춘다. 같은 줄이 한 번 더 나오거나 사라져도 실패한다.
const allowed = [
  `src-tauri/src/main.rs:    const ALLOW: &[&str] = &["notebooklm.google.com", "github.com", "${domain}"];`,
  `src-tauri/src/main.rs:        assert!(url_host_allowed("https://www.${domain}/").is_ok(), "홈페이지(본체 다운로드) 허용");`,
  `src-tauri/src/main.rs:        assert!(url_host_allowed("https://${domain}/download").is_ok(), "홈페이지 apex 허용");`,
  `ui/src/publicdocs.test.ts:  // publish-docs-118(master#d93a6088 브리프 §2-4): www 만이 아니라 원작자 홈페이지·연락처 주소 전부(${domain} · cysinsight@…)`,
  `ui/src/ourinstallurl.test.ts:const domain = "${domain}";`,
];

function* files(dir: string): Generator<string> {
  for (const entry of readdirSync(new URL(`../../${dir}/`, import.meta.url), { withFileTypes: true })) {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) yield* files(path);
    else if (entry.isFile()) yield path;
  }
}

test("cx-cysr-fix-s1-1225 설치 안내에 원작자 주소가 없고 허용한 줄만 남는다", () => {
  const found: string[] = [];
  const paths = [
    ...files("src"),
    ...files("src-tauri/src"),
    ...files("ui/src"),
    "ui/index.html",
    ...files("cysjavis-pack"),
  ];
  for (const path of paths) {
    const text = read(path);
    if (text.includes("\0")) continue; // 바이너리
    for (const line of text.split(/\r?\n/)) {
      if (line.toLowerCase().includes(domain)) found.push(`${path}:${line}`);
    }
  }
  expect(found.sort()).toEqual(allowed.sort());
});

test("cx-cysr-fix-s1-1225 재설치 안내는 줄바꿈을 살려 한 줄에 한 동작으로 보인다", () => {
  expect(read("ui/src/main.ts")).toContain('stickyToast("bundle-damaged", "health", ');
  expect(read("ui/src/style.css")).toMatch(/\.toast\.health \.toast-detail \{[^}]*white-space: pre-line/);
});
