// 드롭·붙여넣기 경로를 PTY로 타이핑할 때 셸이 경로를 '단일 인자'로 안전하게 받도록 인용한다 — 순수 함수.
//
// main.ts의 드롭/붙여넣기 핸들러는 이 함수에 배선만 하고, navigator 플랫폼 판별은 호출측이 넘긴다(테스트 격리).
// 순수 함수라 공백·따옴표·한글 경로를 결정론으로 회귀 테스트할 수 있다(shellquote.test.ts).

// POSIX 셸: 작은따옴표로 감싸고 내부 '만 '\'' 로 끊어 이스케이프한다.
// 작은따옴표 안에서는 $·"·\·공백·한글이 전부 리터럴이라 안전. 빈 문자열도 ''로 유효.
export function shellQuotePosix(p: string): string {
  return "'" + p.replace(/'/g, "'\\''") + "'";
}

// Windows(cmd/PowerShell): 큰따옴표로 감싸고 내부 "는 "" 로 이스케이프(양 셸 공통 관용).
// 공백·한글 경로는 큰따옴표만으로 단일 인자 보장.
export function shellQuoteWindows(p: string): string {
  return '"' + p.replace(/"/g, '""') + '"';
}

// 플랫폼(isWindows)에 맞는 인용을 고른다.
export function shellQuote(p: string, isWindows: boolean): string {
  return isWindows ? shellQuoteWindows(p) : shellQuotePosix(p);
}

// PowerShell 글자 그대로(1.1.33 N33): 홑따옴표 안에서는 $·백틱이 안 풀린다. PowerShell 은 굽은 홑따옴표(‘ ’ ‚ ‛)도 닫는 따옴표로 읽어 함께 두 번 적는다.
function psLiteral(p: string): string {
  return "'" + p.replace(/['\u2018-\u201b]/g, "$&$&") + "'";
}

// 그 창의 셸이 PowerShell 인가. shell = 데몬 surface.list 의 `shell`: 글 = CYS_SHELL · null(빈 글) = 안 바꿈 = 윈도우 기본 PowerShell ·
// undefined = 키가 없음(옛 데몬 · 목록을 못 받음) = **모름** → 종전 글자 그대로(1.1.33 K4-2). CYS_SHELL=cmd 등은 홑따옴표를 모른다.
function isPowerShell(isWindows: boolean, shell?: string | null): boolean {
  return isWindows && shell !== undefined && (!shell || /(^|[\\/])(powershell|pwsh)(\.exe)?$/i.test(shell));
}

// 셸 창에 넣을 인자 하나. PowerShell 은 큰따옴표 안의 $·백틱을 풀고 굽은 큰따옴표(“ ” „)를 닫는 따옴표로 읽으므로 그 글자가 있을 때만 홑따옴표로 —
// 보통 경로(공백·한글·작은따옴표·대괄호)는 종전 글자 그대로다. 에이전트 입력칸에 넣는 경로는 셸이 안 읽으므로 shellQuote 를 그대로 쓴다.
export function shellArg(p: string, isWindows: boolean, shell?: string | null): string {
  return isPowerShell(isWindows, shell) && /[$`\u201c-\u201e]/.test(p) ? psLiteral(p) : shellQuote(p, isWindows);
}

// 셸 창에 넣을 cd 한 줄. PowerShell 의 cd 는 따옴표와 상관없이 [ ] 를 찾기 무늬로 읽는다 → 그 글자가 있으면 -LiteralPath.
export function cdLine(p: string, isWindows: boolean, shell?: string | null): string {
  return isPowerShell(isWindows, shell) && /[$`[\]\u201c-\u201e]/.test(p) ? `cd -LiteralPath ${psLiteral(p)}` : `cd ${shellQuote(p, isWindows)}`;
}

// 여러 경로를 각각 인용해 공백으로 연결(드롭 다중 파일 · 셸 창).
export function shellQuoteJoin(paths: string[], isWindows: boolean, shell?: string | null): string {
  return paths.map((p) => shellArg(p, isWindows, shell)).join(" ");
}
