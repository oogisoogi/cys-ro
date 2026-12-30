// (1.1.29 · TICKET=cysr1129-ui-1230 · UI-1126 묶음 5 A · 박사님 11-17 설계 P2-DESIGN §10 「1회 안내」)
// 「대화 화면」 이 있다는 것을 마스터가 말로 한 번 알려 준다 — 앱은 쉬고 있는 마스터에게 부탁 한 건만 넣는다(데몬 큐 · 기계 표지).
//
// ★깃발이 꺼져 있다(master#0e1394bd ②): 마스터의 선택지 창을 대화 화면이 알려 주는 신호(㉠ · 데몬)가 든 판에서만 켠다.
//   안내는 기기마다 한 번뿐이라, 꺼져 있는 동안에는 「한 번 봤음」 표지를 읽지도 쓰지도 않고 조회도 0 이다 → 켠 판에서 처음 한 번 나간다.
import type { MasterRow } from "./judge/gate";
import { pickView, VIEW_KEY } from "./judge/viewpick";

/** ㉠ 신호가 들어간 판에서 true 로. */
export const CHAT_NOTICE_ON = false;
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
  now(): number;
}

/** 쉬고 있는가 — 살아 있고 · 대화가 이어져 있고(첫 기동 관문 뒤) · 일하지 않고 · 입력줄이 비었다. 모르는 값이 있으면 아니다. */
const resting = (m: MasterRow | null | undefined): m is MasterRow =>
  !!m && m.agent_alive === true && !m.working && (m.gate_pending === null || m.gate_pending === undefined) && !!m.registered_session_id && m.pending_input_bytes === 0;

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
      if (!resting(m)) {
        rested = null;
        return false;
      }
      if (rested !== m.surface_id) {
        rested = m.surface_id;
        return false;
      }
      const r = (await d.invoke("chat_send", { socket: null, surfaceId: m.surface_id, text: CHAT_NOTICE_TEXT, kind: "auto" })) as { outcome?: unknown } | null;
      if (r?.outcome === "queued") d.set(CHAT_NOTICE_KEY, JSON.stringify({ v: 1, shownAt: d.now() }));
      return r?.outcome !== "failed"; // 확실히 안 들어간 것만 다시 · 모르면 이번 실행에서는 그만(두 번 말하지 않게)
    } catch {
      return true; // 들어갔는지 모름
    } finally {
      busy = false;
    }
  };
}
