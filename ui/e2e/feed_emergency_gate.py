#!/usr/bin/env python3
"""승인 창 = 비상만 — 실제 번들 화면 게이트(TICKET=cysr-1125-owner-asks-1223 ㉮ · 수동 실행 — CI 미배선).

일곱 장면(같은 대기 요청 셋 = 도우미 허락 · 알림 · 끝난 허락):
  alive   마스터 살아 있음 → 상황판 숫자 0 · 창은 설명문 + 숨긴 2건 한 줄 + 「지금은 비상이 없습니다」 · 「모두 보기」 누르면 종전 목록 · 닫았다 열면 비상만
  gone    마스터 없음(40초 넘게) → 상황판 숫자 = 창에 보이는 비상 수 · 도우미 허락만 보임
  dept    마스터 살아 있음 · 부서 하나가 목록에 답 안 함 → 「비상이 없습니다」 안 씀 · 그 부서가 보임 · 숫자 「?」
  off     마스터 살아 있음 · 부서 하나는 닫은 기록이 있고 소켓을 듣는 쪽 없음 → 숫자 없음 · 「지금은 비상이 없습니다」 · 그 부서 안 보임
  unread  마스터 살아 있음 · 부서 등록부를 못 읽음 → 「비상이 없습니다」 안 씀 · 숫자 「?」
  never   마스터 좌석은 있는데 생존 모름(agent_alive null) + 무응답 알림 · 40초 넘게 → 비상 1
  all     되돌림 값 cys-feed-all=1 → 종전 목록과 종전 글
실행: CHROME_PATH=<chrome-headless-shell> <playwright python3> ui/e2e/feed_emergency_gate.py [그림 폴더]
"""
import http.server
import json
import os
import sys
import threading
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import statusboard_gate as sbg  # noqa: E402

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(os.environ.get("TMPDIR", "/tmp")) / "feed_emergency"
WRAP = """
(() => { const c = window.__TAURI__.core, inv = c.invoke; const S = window.__SCENE;
  const it = (id, kind, title, status) => ({ request_id: id, kind, title, body: '본문', surface_id: 9999, status, decision: status === 'pending' ? null : 'allow', created_at: Date.now() / 1000 - 5 });
  const items = [it('a', 'approval', '도우미 허락 요청', 'pending'), it('b', 'warn', '정보 알림', 'pending'), it('c', 'approval', '끝난 허락', 'resolved')];
  c.invoke = async (cmd, a) => {
    if (cmd === 'feed_list_all') return { depts_read: S !== 'unread', sockets: [{ socket: 's', dept: null, ok: true, items: items.filter((x) => !a?.status || x.status === a.status) }, ...(S === 'dept' ? [{ socket: 'd1', dept: 'design', display_name: '디자인부', ok: false, items: [], error: 'timeout' }] : S === 'off' ? [{ socket: '/x/cys-dept-design/cys.sock', dept: 'design', display_name: '디자인부', ok: false, closed: true, items: [], error: 'cannot connect to cysd at /x/cys-dept-design/cys.sock: No such file or directory (os error 2)' }] : [])] };
    if (cmd === 'default_socket_slug') return 'slug';
    const r = await inv(cmd, a);
    if (cmd === 'org_status') { r.feed = { pending: 2 }; if (S === 'never') for (const x of r.surfaces ?? []) if (x.role === 'master') { x.agent_alive = null; x.idle_secs = 500; } if (S === 'gone') r.surfaces = (r.surfaces ?? []).filter((x) => x.role !== 'master'); }
    return r;
  }; })();
"""
TEXT = "() => document.getElementById('cc-feed-items').innerText"


def main() -> int:
    from playwright.sync_api import sync_playwright

    OUT.mkdir(parents=True, exist_ok=True)
    h = type("Q", (http.server.SimpleHTTPRequestHandler,), {"log_message": lambda *a: None})
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), lambda *a, **kw: h(*a, directory=str(sbg.DIST), **kw))
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    js = [dict(sock=s[0], sid=s[1], no=s[2], role=s[3], cwd=s[4], act=s[5], raw=s[6], approval=False, self=s[8], task=s[9], ctx=s[10]) for s in sbg.W7]
    shim = sbg.SHIM.replace("__SEATS__", json.dumps(js)).replace("__DEPTS__", "[]").replace("__BASE__", sbg.BASE)
    try:
        with sync_playwright() as p:
            exe = os.environ.get("CHROME_PATH")
            br = p.chromium.launch(executable_path=exe) if exe else p.chromium.launch()
            pages = {}
            for scene in ("alive", "gone", "dept", "off", "unread", "never", "all"):  # 셋을 함께 띄워 기다림(10초 고리 · 30초 유예)을 한 번만 한다
                pg = br.new_context(viewport={"width": 1440, "height": 900}).new_page()
                errs: list[str] = []
                pg.on("pageerror", lambda e, errs=errs: errs.append(str(e)[:200]))
                pg.add_init_script(f"window.__SCENE = '{scene}';" + ("localStorage.setItem('cys-feed-all', '1');" if scene == "all" else ""))
                pg.add_init_script(shim)
                pg.add_init_script(WRAP)
                pg.goto(f"http://127.0.0.1:{httpd.server_address[1]}/index.html")
                pages[scene] = (pg, errs)
            pages["never"][0].wait_for_timeout(3000)
            sid = next(s[1] for s in sbg.W7 if s[3] == "master")
            pages["never"][0].evaluate(f"() => window.__emit('daemon-event', {{ type: 'event', seq: 1, name: 'master.deadman', category: 'surface', surface_id: {sid}, socket_slug: 'slug', payload: {{ role: 'master', axis: 'agent_never_started', idle_secs: 500 }} }})")
            pages["gone"][0].wait_for_timeout(44000)
            for scene, (pg, errs) in pages.items():
                print(f"== {scene}")
                chip = pg.evaluate("() => document.querySelector('.ws-board-approvals')?.textContent ?? null")
                pg.evaluate("() => { const b = document.querySelector('.ws-board-approvals') ?? document.getElementById('btn-cc'); b.click(); }")
                pg.wait_for_timeout(700)
                t, note = pg.evaluate(TEXT), pg.evaluate("() => document.getElementById('cc-feed-note').innerText")
                pg.screenshot(path=str(OUT / f"{scene}.png"))
                if scene == "alive":
                    sbg.check(chip is None, f"마스터가 살아 있으면 상황판 숫자 없음 {chip}")
                    sbg.check(note.startswith("이 창은 비상 통로입니다."), "설명문")
                    sbg.check("2건은 여기 띄우지 않았습니다" in t and "지금은 비상이 없습니다." in t and "도우미 허락" not in t, f"빈 창 + 숨긴 2건 한 줄 {t!r}")
                    pg.click("text=모두 보기")
                    pg.wait_for_timeout(500)
                    t2 = pg.evaluate(TEXT)
                    sbg.check(all(x in t2 for x in ("도우미 허락 요청", "정보 알림", "끝난 허락", "비상만 보기")), "「모두 보기」 = 종전 목록")
                    pg.screenshot(path=str(OUT / "alive-all.png"))
                    for _ in range(2):  # 닫았다 다시 연다
                        pg.evaluate("() => document.getElementById('btn-cc').click()")
                        pg.wait_for_timeout(500)
                    sbg.check("도우미 허락" not in pg.evaluate(TEXT), "닫았다 열면 비상만")
                elif scene == "gone":
                    sbg.check(chip == "승인 요청 1", f"상황판 숫자 = 비상 수 {chip}")
                    sbg.check("도우미 허락 요청" in t and "정보 알림" not in t and "끝난 허락" not in t and "1건은 여기" in t, f"결정 요청만 보임 {t!r}")
                elif scene == "dept":
                    sbg.check(chip == "승인 요청 ?", f"숫자에 모름 표시 {chip}")
                    sbg.check("지금은 비상이 없습니다" not in t and "응답하지 않는 곳" in t and "디자인부" in t and "모두 보기" in t, f"답 없는 부서를 말함 {t!r}")
                elif scene == "off":
                    sbg.check(chip is None, f"꺼 둔 부서는 숫자에 모름을 안 붙임 {chip}")
                    sbg.check("지금은 비상이 없습니다." in t and "디자인부" not in t and "응답하지 않는 곳" not in t, f"꺼 둔 부서 = 확인됨 {t!r}")
                elif scene == "unread":
                    sbg.check(chip == "승인 요청 ?" and "지금은 비상이 없습니다" not in t and "다 확인하지 못했습니다" in t, f"등록부를 못 읽음 = 모름 {chip} {t!r}")
                elif scene == "never":
                    sbg.check(chip == "승인 요청 1?", f"못 뜬 마스터 = 비상 1(생존은 여전히 모름) {chip}")
                    sbg.check("도우미 허락 요청" in t and "마스터 상태를 아직" in t, f"결정 요청이 보임 {t!r}")
                else:
                    sbg.check(note.startswith("노드·CSO·워커가") and all(x in t for x in ("도우미 허락 요청", "정보 알림", "끝난 허락")) and "모두 보기" not in t, "되돌림 = 종전 목록·종전 글")
                sbg.check(not errs, f"콘솔 오류 0 {errs[:3]}")
            br.close()
    finally:
        httpd.shutdown()
    print("\nRESULT:", "PASS" if not sbg.failures else f"FAIL ({len(sbg.failures)})")
    return 0 if not sbg.failures else 1


if __name__ == "__main__":
    sys.exit(main())
