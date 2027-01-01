// (1.1.29 · TICKET=cysr1129-ui-1230 · UI-1126 묶음 5 A · 박사님 11-17 설계 P2-DESIGN §10 「1회 안내」)
// 「대화 화면」 이 있다는 것을 마스터가 말로 한 번 알려 준다 — 앱은 쉬고 있는 마스터에게 부탁 한 건만 넣는다(데몬 큐 · 기계 표지).
//
// ★1.1.33(TICKET=cysr1133-c-0101 P8)에서 켰다 — 기다리던 신호(㉠ 마스터의 선택지 창 = org.status `question_open`)가 데몬과 대화 화면에 들어와 있다.
//   고를 창이 떠 있거나 그 칸을 모르는 옛 데몬이면 보내지 않고 다음 걸음에 다시 본다. 안내는 기기마다 한 번뿐이다.
import { approvalSeatsOf, type MasterRow, sendGate } from "./judge/gate";
import { pickView, VIEW_KEY } from "./judge/viewpick";

export const CHAT_NOTICE_ON = true;
export const CHAT_NOTICE_KEY = "cys-view-notice";
export const CHAT_NOTICE_POLL_MS = 30_000;
export const CHAT_NOTICE_TEXT =
  "[cysr 안내 · 1회] 『대화 화면』을 골라 쓸 수 있습니다. 사용자에게 한 번만 쉬운 말로 알려 주세요: 오른쪽 위 『대화 화면』을 누르면 터미널 없이 저와 대화로 일을 맡길 수 있고, 『작업 화면』을 누르면 언제든 지금 화면으로 돌아옵니다. 고르지 않으면 지금 화면 그대로입니다.";

export interface ChatNoticeDeps {
  get(k: string): string | null;
  set(k: string, v: string): void;
  /** 본부 마스터 행 — undefined = 조회 실패 · null = 없음 */
  master(): Promise<MasterRow | null | undefined>;
  invoke(cmd: string, args: Record<string, unknown>): Promise<unknown>;
  /** 지금 대화 화면이 열려 있는가 — 알림을 눌러 잠깐 연 것은 저장된 선택(VIEW_KEY)에 안 남는다 */
  inChat?(): boolean;
  now(): number;
}

/** 30초마다 한 번 부르는 걸음. 돌려주는 값 true = 더 부를 일 없음. 두 번 잇달아 쉬고 있을 때만 보낸다(하던 일 사이의 짧은 쉼이 아니게). */
export function createChatNotice(d: ChatNoticeDeps, on: boolean = CHAT_NOTICE_ON): () => Promise<boolean> {
  let rested: number | null = null;
  let busy = false;
  return async () => {
    if (!on) return true; // 꺼짐 = 읽기 0 · 쓰기 0 · 조회 0
    if (busy) return false;
    busy = true;
    try {
      if (d.get(CHAT_NOTICE_KEY) !== null) return true;
      if (pickView(d.get(VIEW_KEY), ["chat", "work"]) === "chat") return true; // 이미 대화 화면을 쓰는 분
      const m = await d.master();
      // 쉬고 있는가 = 대화 화면이 글을 넣기 앞에 보는 그 문(모르는 값이 있으면 아니다) + 대화가 이어져 있음 · 일하지 않음.
      // 승인 카드가 서 있는 동안 데몬은 question_open 을 거짓으로 보내므로 승인 목록도 함께 본다.
      const asks = m?.question_open === false && m.registered_session_id ? await d.invoke("feed_list", { status: "pending" }).catch(() => null) : null;
      if (!m || d.inChat?.() || !sendGate({ master: m, approvalSeats: approvalSeatsOf(asks), busyPasteOk: false }).ok) {
        rested = null;
        return false;
      }
      if (rested !== m.surface_id) {
        rested = m.surface_id;
        return false;
      }
      const r = (await d.invoke("chat_send", { socket: null, surfaceId: m.surface_id, text: CHAT_NOTICE_TEXT, kind: "auto" })) as { outcome?: unknown; result?: { held?: unknown } } | null;
      // held = 업데이트 정비 중이라 엔진이 맡아 두었다가 넣는다(접수 번호만 없다)
      if (r?.outcome === "queued" || r?.result?.held === true) d.set(CHAT_NOTICE_KEY, JSON.stringify({ v: 1, shownAt: d.now() }));
      return r?.outcome !== "failed"; // 확실히 안 들어간 것만 다시 · 모르면 이번 실행에서는 그만(두 번 말하지 않게)
    } catch {
      return true; // 들어갔는지 모름
    } finally {
      busy = false;
    }
  };
}
