// seatask1122.test.ts — 승인 창 좌석 줄 툴팁 「묻는 것」 · TICKET=cysr-1122-ui-board-1202 E#3
// 바깥 증거: UXBENCH-1201 #3(오르카 v1.4.281 #48671 아이디어만) · 결정 master#40942bcc(가림 먼저 → 80자).
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { approvalAsks, buildSeatRows, seatInputOf } from "./seatrows";
import { seatRowsSignature, seatRowTitle } from "./seatrowsdom";

const body = (cmd: string, ro = "쓰기·삭제 가능") => `Do you want to proceed?\n— 명령 원문:\n${cmd}\n— 읽기 전용 판정(기계 추정 · 근거 아님): ${ro}`;
const item = (sid: number, cmd: string, at: number, o: Record<string, unknown> = {}) => ({ kind: "approval", status: "pending", surface_id: sid, created_at: at, request_id: `daemon-${sid}-${at}`, body: body(cmd), ...o });
const feed = (items: unknown[], socket: string | null = null) => ({ sockets: [{ socket, dept: socket === null ? null : 3, items }] });
const tok = ["sk-", "abcdefghijklmnop1234567"].join("");

describe("approvalAsks — 좌석 열쇠별 묻는 것", () => {
  test("명령 앞 80자(가림 먼저) + 기계 추정 한 줄 · 열쇠 모양 = approvalSeatKeys", () => {
    const m = approvalAsks(feed([item(5, `curl -H 'x: ${tok}' https://a.example`, 10)]));
    const ask = m.get("undefined#5") ?? "";
    expect(ask.startsWith("묻는 것: curl -H 'x: [가림]' https://a.example")).toBe(true);
    expect(ask.includes(tok.slice(3))).toBe(false);
    expect(ask).toContain("기계 추정(근거 아님): 쓰기·삭제 가능");
  });
  test("같은 좌석 여럿 = 가장 늦게 온 것 · 승인 아님·끝난 것·명령 없음은 건너뜀 · 꼴 틀림 = 빈 표", () => {
    const m = approvalAsks(
      feed([item(5, "ls old", 10), item(5, "rm -rf build", 20), item(6, "x", 30, { status: "resolved" }), item(7, "y", 30, { kind: "notice" }), { kind: "approval", status: "pending", surface_id: 8, created_at: 1, body: "명령 꼴 없음" }]),
    );
    expect((m.get("undefined#5") ?? "").startsWith("묻는 것: rm -rf build")).toBe(true);
    expect([...m.keys()]).toEqual(["undefined#5"]);
    expect(approvalAsks(null).size).toBe(0);
    expect(approvalAsks({ sockets: "x" }).size).toBe(0);
  });
  test("부서 소켓 열쇠", () => {
    expect(approvalAsks(feed([item(2, "make", 1)], "/tmp/d.sock")).has("/tmp/d.sock#2")).toBe(true);
  });
});

describe("좌석 줄 툴팁 · 서명", () => {
  const s = { display_no: 31, role: "worker", title: "31 · Opus · site", cwd: "/w/site", exited: false };
  test("막힘(승인 창) 좌석 툴팁에 묻는 것 · 서명에 들어감(바뀌면 다시 그림)", () => {
    const a = buildSeatRows([seatInputOf(5, s, "input", undefined, true, false, "묻는 것: rm -rf build")]);
    const b = buildSeatRows([seatInputOf(5, s, "input", undefined, true, false, "묻는 것: ls")]);
    expect(seatRowTitle(a.groups[0].rows[0])).toContain("\n묻는 것: rm -rf build");
    expect(seatRowsSignature(a)).not.toBe(seatRowsSignature(b));
  });
  test("막힘이 아니면 묻는 것 없음(낡은 값이 남지 않게) · 없으면 종전 툴팁 그대로", () => {
    const w = buildSeatRows([seatInputOf(5, s, "working", undefined, false, false, "묻는 것: rm -rf build")]);
    expect(seatRowTitle(w.groups[0].rows[0])).not.toContain("묻는 것");
    const old = buildSeatRows([seatInputOf(5, s, "input", undefined, true, false)]);
    expect(seatRowTitle(old.groups[0].rows[0])).not.toContain("묻는 것");
  });
});

// (master#40942bcc) 대화 화면 승인 띠의 명령 원문(views/chat/band.ts)도 같은 가림 함수 — 가린 자리는 [가림] 으로 남는다(통째로 사라지지 않음 · 표본 = redact.test.ts).
describe("대화 화면 승인 띠 = 같은 가림", () => {
  const band = readFileSync(new URL("./views/chat/band.ts", import.meta.url), "utf8") as string;
  test("cvb-cmd 는 redactForDisplay 를 거친다 · 원문 그대로 꽂기 0 · 안내 문구에 [가림] 뜻", () => {
    expect(band.includes('el("pre", "cvb-cmd", redactForDisplay(a.command || a.excerpt))')).toBe(true);
    expect(band.includes('el("pre", "cvb-cmd", a.command || a.excerpt)')).toBe(false);
    expect(band.includes("[가림]")).toBe(true);
  });
});
