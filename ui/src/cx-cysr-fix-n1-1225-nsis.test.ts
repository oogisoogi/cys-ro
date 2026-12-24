import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";

const hook = readFileSync(new URL("../../src-tauri/nsis-hooks.nsh", import.meta.url), "utf8");
const lines = hook.slice(hook.indexOf("cys_txn_probe:"), hook.indexOf("cys_txn_notheld:"))
  .split(/\r?\n/).map((s) => s.trim()).filter((s) => s && !s.startsWith(";"));

it("잠금 파일을 열 때만 오류를 받고 성공한 핸들의 옛 오류는 잠금 판정 전에 지운다", () => {
  const open = lines.findIndex((s) => s.includes("kernel32::CreateFileW("));
  expect(lines[open].endsWith(" p .r0 ?e'")).toBe(true);
  expect(lines.slice(1, open)).toEqual([
    'StrCpy $CysTxnOpenErr "0"',
    'IfFileExists "$LOCALAPPDATA\\cys-update\\txn.lock" 0 cys_txn_notheld',
    "Push $0",
  ]);
  expect(lines.slice(open + 1, open + 7)).toEqual([
    "Pop $CysTxnOpenErr", "StrCpy $CysTxnH $0", "Pop $0", "StrCpy $CysTxnLk $CysTxnH",
    "IntPtrCmp $CysTxnH -1 cys_txn_held 0 0", 'StrCpy $CysTxnOpenErr "0"',
  ]);
  expect(lines).toContain('StrCmp $CysTxnTmp "0" cys_txn_locked 0');
  expect(lines).toContain("IntPtrCmp $CysTxnLk -1 cys_txn_refuse 0 0");
});

it("열기 오류 5만 관리자 안내, 공유 위반과 잠금 실패는 5분 안내, 무인 설치는 상자 없이 6", () => {
  const refusal = lines.slice(lines.indexOf("cys_txn_refuse:") + 1).filter((s) => !s.startsWith("DetailPrint "));
  const box = /^MessageBox MB_ICONINFORMATION ".*Right-click .*Run as administrator.*Nothing was changed by this instance\."$/;
  expect(refusal.map((s) => box.test(s) ? "관리자 안내 상자" : s)).toEqual([
    'StrCmp $CysTxnOpenErr "5" 0 cys_txn_busy',
    "IfSilent cys_txn_quit 0",
    "관리자 안내 상자",
    "Goto cys_txn_quit",
    "cys_txn_busy:",
    "IfSilent cys_txn_quit 0",
    'MessageBox MB_ICONINFORMATION "Jarvis is switching to the new version right now.$\\r$\\nPlease run this installer again in 5 minutes.$\\r$\\nNothing was changed by this instance."',
    "cys_txn_quit:", "SetErrorLevel 6", "Quit",
  ]);
});
