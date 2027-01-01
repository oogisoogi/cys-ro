// shellquote.ts 순수 함수 회귀 테스트 (bun test — 신규 의존성 0).
//
// PTY로 타이핑되는 경로가 셸에서 '단일 인자'로 복원되는지 — 공백·작은따옴표·한글·다중 파일·Windows 큰따옴표.
import { describe, it, expect } from "bun:test";
import { shellQuotePosix, shellQuoteWindows, shellQuote, shellQuoteJoin, cdLine } from "./shellquote";

describe("shellQuotePosix — 작은따옴표 감싸기", () => {
  it("공백 경로", () => {
    expect(shellQuotePosix("/tmp/a b.png")).toBe("'/tmp/a b.png'");
  });
  it("작은따옴표 포함 경로는 '\\'' 로 끊어 이스케이프", () => {
    expect(shellQuotePosix("/tmp/it's.png")).toBe("'/tmp/it'\\''s.png'");
  });
  it("한글 경로는 그대로 리터럴", () => {
    expect(shellQuotePosix("/사용자/바탕 화면/그림.png")).toBe("'/사용자/바탕 화면/그림.png'");
  });
  it("빈 문자열도 유효한 빈 인자", () => {
    expect(shellQuotePosix("")).toBe("''");
  });
  it("$·\"·\\ 등 특수문자는 작은따옴표 안에서 리터럴", () => {
    expect(shellQuotePosix('/tmp/$a "b" \\c')).toBe("'/tmp/$a \"b\" \\c'");
  });
});

describe("shellQuoteWindows — 큰따옴표 감싸기", () => {
  it("공백 경로", () => {
    expect(shellQuoteWindows("C:\\Users\\x y\\img.png")).toBe('"C:\\Users\\x y\\img.png"');
  });
  it("큰따옴표 포함은 \"\" 로 이스케이프", () => {
    expect(shellQuoteWindows('C:\\x"y.png')).toBe('"C:\\x""y.png"');
  });
  it("한글 경로", () => {
    expect(shellQuoteWindows("C:\\사용자\\바탕 화면\\그림.png")).toBe('"C:\\사용자\\바탕 화면\\그림.png"');
  });
});

describe("shellQuote — 플랫폼 분기", () => {
  it("isWindows=false → POSIX", () => {
    expect(shellQuote("/tmp/a b.png", false)).toBe("'/tmp/a b.png'");
  });
  it("isWindows=true → Windows", () => {
    expect(shellQuote("C:\\a b.png", true)).toBe('"C:\\a b.png"');
  });
});

describe("shellQuoteJoin — 다중 파일 공백 연결", () => {
  it("여러 경로 각각 인용 후 공백 연결(POSIX)", () => {
    expect(shellQuoteJoin(["/tmp/a b.png", "/tmp/c.txt"], false)).toBe("'/tmp/a b.png' '/tmp/c.txt'");
  });
  it("빈 배열은 빈 문자열", () => {
    expect(shellQuoteJoin([], false)).toBe("");
  });
  it("Windows 다중", () => {
    expect(shellQuoteJoin(["C:\\a b.png", "C:\\c.txt"], true)).toBe('"C:\\a b.png" "C:\\c.txt"');
  });
});

describe("1.1.33 N33 — 윈도우 셸 창에 넣는 경로의 $ · 백틱 · [ ] 가 풀리지 않는다", () => {
  it("보통 경로(공백 · 한글 · 작은따옴표)는 종전 글자 그대로", () => {
    for (const p of ["C:\\plain", "C:\\한글 폴더", "C:\\it's"]) {
      expect(cdLine(p, true, null)).toBe(`cd "${p}"`);
      expect(shellQuoteJoin([p], true, null)).toBe(`"${p}"`);
    }
  });
  it("cd = -LiteralPath + 홑따옴표", () => {
    expect(cdLine("C:\\[공유] 자료", true, null)).toBe("cd -LiteralPath 'C:\\[공유] 자료'");
    expect(cdLine("C:\\$old", true, null)).toBe("cd -LiteralPath 'C:\\$old'");
    expect(cdLine("C:\\a`tb", true, null)).toBe("cd -LiteralPath 'C:\\a`tb'");
  });
  it("홑따옴표를 닫는 글자(곧은 것 · 굽은 것)는 두 번 적는다", () => {
    expect(cdLine("C:\\it's $x", true, null)).toBe("cd -LiteralPath 'C:\\it''s $x'");
    expect(shellQuoteJoin(["C:\\a’b$(1)"], true, null)).toBe("'C:\\a’’b$(1)'");
  });
  it("끌어 놓기 인자 = $ · 백틱만 홑따옴표 · 대괄호만 있으면 종전 꼴", () => {
    expect(shellQuoteJoin(["C:\\$old\\a.txt", "C:\\[공유] b.txt"], true, null)).toBe("'C:\\$old\\a.txt' \"C:\\[공유] b.txt\"");
  });
  it("CYS_SHELL 을 cmd · bash 로 바꾼 창은 어느 글자든 종전 그대로 · PowerShell 은 경로로 적혀도 알아봄", () => {
    for (const sh of ["cmd.exe", "C:\\Windows\\System32\\cmd.exe", "CMD", "C:/Program Files/Git/bin/bash.exe"]) {
      expect(cdLine("C:\\[a] $b", true, sh)).toBe('cd "C:\\[a] $b"');
      expect(shellQuoteJoin(["C:\\$b"], true, sh)).toBe('"C:\\$b"');
    }
    for (const sh of [null, "", "powershell.exe", "C:\\Program Files\\PowerShell\\7\\pwsh.exe"]) {
      expect(cdLine("C:\\$b", true, sh)).toBe("cd -LiteralPath 'C:\\$b'");
    }
  });
  it("K4-2 — 셸을 모르면(키 없음 = 옛 데몬) 종전 그대로 · 키가 비어 있으면(null) PowerShell 꼴", () => {
    expect(cdLine("C:\\[a] $b", true, undefined)).toBe('cd "C:\\[a] $b"');
    expect(shellQuoteJoin(["C:\\$b"], true)).toBe('"C:\\$b"');
    expect(cdLine("C:\\[a] $b", true, null)).toBe("cd -LiteralPath 'C:\\[a] $b'");
  });
  it("K4-1 — 굽은 큰따옴표 석 자(“ ” „)도 홑따옴표로", () => {
    for (const q of ["“", "”", "„"]) {
      expect(cdLine(`C:\\${q}새${q}`, true, null)).toBe(`cd -LiteralPath 'C:\\${q}새${q}'`);
      expect(shellQuoteJoin([`C:\\${q}새`], true, null)).toBe(`'C:\\${q}새'`);
      expect(cdLine(`C:\\${q}새`, true, "cmd.exe")).toBe(`cd "C:\\${q}새"`);
    }
  });
  it("맥 · 리눅스는 어느 글자든 종전 그대로", () => {
    for (const p of ["/a/$old", "/a/[공유] 자료", "/a/it's", "/a/“새”"]) {
      expect(cdLine(p, false, null)).toBe(`cd ${shellQuotePosix(p)}`);
      expect(shellQuoteJoin([p], false, null)).toBe(shellQuotePosix(p));
    }
  });
});
