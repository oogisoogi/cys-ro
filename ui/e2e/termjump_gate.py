#!/usr/bin/env python3
"""작업 칸 「↓ 맨 아래로」 게이트 — TICKET=ux-cards-1230(카드 1).

실제 번들(ui/dist) + __TAURI__ 대역 + headless 브라우저(기본 chromium · GATE_ENGINE=webkit) — 데몬·앱 기동 0.
단언: 바닥 = 안 보임 · 한 화면 이하로 올라감 = 안 보임 · 한 화면 넘게 = 보임(칸 안 · 이름 「맨 아래로」) · 위를 보는 동안 출력 300줄이 쏟아져도 숨김 값 변화 0(깜빡임 0) ·
  보던 줄 그대로 · 누르면 바닥 + 숨음 + 글쇠 초점 그대로(다른 창에 있던 초점도) · 누른 뒤 새 출력을 다시 따라감 · 대체 화면 = 안 보임 ·
  좁은 화면(390×700) 단추가 칸 밖으로 안 나감 · 단추 때문에 는 데몬 조회 0 · 페이지 오류 0.
실행: CHROME_PATH=<chrome-headless-shell> cys run -- <playwright python3> ui/e2e/termjump_gate.py   (TERMJUMP_SHOTS=<폴더> = 그림 · GATE_DIST=<폴더> = 다른 번들)
"""
import base64
import http.server
import json
import os
import sys
import tempfile
import threading
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from selection_gate import SHIM  # noqa: E402

UI = Path(__file__).resolve().parent.parent
DIST = Path(os.environ["GATE_DIST"]) if os.environ.get("GATE_DIST") else UI / "dist"
OUT = Path(os.environ.get("TERMJUMP_SHOTS") or Path(tempfile.gettempdir()) / "cys-gate-evidence" / "termjump")
BASE = "/sandbox/cys.sock"
SEATS = [dict(sock=BASE, sid=i, no=900 + i, role=r, cwd="/u/axdev", act="working", raw="active", approval=False, task=None, ctx=30, stable=5)
         for i, r in ((1, "master"), (3, "worker"))]
# 대역의 listeners 는 닫힌 변수라 listen 을 한 겹 싸서 출력 사건을 쏠 손잡이만 얻는다.
EMIT = r"""(() => { const L = {}; const ev = window.__TAURI__.event; const old = ev.listen;
  ev.listen = (n, h) => { (L[n] ??= []).push(h); return old(n, h); };
  window.__out = (sid, b64) => { const hs = L['sim-out-' + sid] ?? []; hs.forEach((h) => h({ payload: b64 })); return hs.length; }; })();"""
ST = r"""(sid) => { const p = document.querySelector(`#root .pane[data-sid="${sid}"]`), h = p?.querySelector('.term-host'), b = p?.querySelector('.term-jump');
  if (!b) return { btn: false }; const r = b.getBoundingClientRect(), q = h.getBoundingClientRect();
  const rows = [...h.querySelectorAll('.xterm-rows > div')].map((d) => d.textContent.trim()).filter(Boolean);
  return { btn: true, shown: getComputedStyle(b).display !== 'none', text: b.textContent, name: b.getAttribute('aria-label'), tag: b.tagName, w: r.width, h: r.height,
    inside: r.left >= q.left && r.right <= q.right + 0.5 && r.top >= q.top && r.bottom <= q.bottom + 0.5, top: rows[0] ?? '', last: rows.at(-1) ?? '', n: rows.length,
    focusSid: +(document.activeElement?.closest('.pane')?.dataset.sid ?? 0), paneFocus: [...document.querySelectorAll('#root .pane.focused')].map((x) => +x.dataset.sid) }; }"""

failures: list[str] = []


def check(c: bool, m: str) -> None:
    print(f"  [{'PASS' if c else 'FAIL'}] {m}")
    if not c:
        failures.append(m)


def b64(s: str) -> str:
    return base64.b64encode(s.encode()).decode()


def lines(a: int, b: int) -> str:
    return "".join(f"L{i:04d} 오늘 할 일을 하나씩 정리하고 있어요\r\n" for i in range(a, b))


def main() -> int:
    from playwright.sync_api import sync_playwright

    OUT.mkdir(parents=True, exist_ok=True)
    h = type("Q", (http.server.SimpleHTTPRequestHandler,), {"log_message": lambda *a: None})
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), lambda *a, **kw: h(*a, directory=str(DIST), **kw))
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{httpd.server_address[1]}/index.html"
    shim = SHIM.replace("__SEATS__", json.dumps(SEATS)).replace("__DEPTS__", "[]").replace("__BASE__", BASE)
    engine = os.environ.get("GATE_ENGINE", "chromium")
    try:
        with sync_playwright() as p:
            exe = os.environ.get("CHROME_PATH") if engine == "chromium" else None
            br = getattr(p, engine).launch(**({"executable_path": exe} if exe else {}))

            def page(w: int, ht: int):
                pg = br.new_context(viewport={"width": w, "height": ht}).new_page()
                errs: list[str] = []
                pg.on("pageerror", lambda e: errs.append(str(e)[:200]))
                pg.add_init_script(shim)
                pg.add_init_script(EMIT)
                pg.goto(url)
                pg.wait_for_function("document.querySelectorAll('#root .pane .xterm-rows').length >= 2", timeout=20_000)
                pg.wait_for_timeout(700)
                return pg, errs

            def out(pg, s: str, sid: int = 3) -> None:
                assert pg.evaluate("([s, d]) => window.__out(s, d)", [sid, b64(s)]) == 1, "출력 사건을 받을 창이 없다"
                pg.wait_for_timeout(150)

            def wheel(pg, dy: int, sid: int = 3) -> None:
                b = pg.locator(f'#root .pane[data-sid="{sid}"] .term-host').bounding_box()
                pg.mouse.move(b["x"] + b["width"] / 3, b["y"] + b["height"] / 3)
                pg.mouse.wheel(0, dy)
                pg.wait_for_timeout(250)

            st = lambda pg, sid=3: pg.evaluate(ST, sid)  # noqa: E731

            print(f"== {engine} 1280×800 · 번들 {DIST}")
            pg, errs = page(1280, 800)
            out(pg, lines(0, 400))
            s = st(pg)
            if not s["btn"]:
                check(False, "작업 칸에 「맨 아래로」 단추가 있다")
                return 1
            check(not s["shown"] and s["last"].startswith("L0399"), f"바닥 = 안 보임 ({s['last'][:5]})")
            pg.screenshot(path=str(OUT / "1-bottom.png"))
            pg.locator('#root .pane[data-sid="3"] .term-host').click(position={"x": 40, "y": 40})
            wheel(pg, -120)
            s = st(pg)
            check(not s["shown"] and not s["last"].startswith("L0399"), f"조금(한 화면 이하) 올라감 = 안 보임 (맨 아래 줄 {s['last'][:5]})")
            wheel(pg, -2400)
            s = st(pg)
            check(s["shown"] and s["inside"], f"한 화면 넘게 올라감 = 보임 · 칸 안 ({s['w']:.0f}×{s['h']:.0f})")
            check(s["text"] == "↓ 맨 아래로" and s["name"] == "맨 아래로" and s["tag"] == "BUTTON", f"글·읽어 주는 이름 ({s['text']} · {s['name']})")
            pg.screenshot(path=str(OUT / "2-scrolled-up.png"))

            # 단추 위에서 굴려도 그대로 스크롤(단추가 포인터 밑에 생겨도 휠이 안 끊김)
            b = pg.locator('#root .pane[data-sid="3"] .term-jump').bounding_box()
            pg.mouse.move(b["x"] + b["width"] / 2, b["y"] + b["height"] / 2)
            pg.mouse.wheel(0, -340)
            pg.wait_for_timeout(250)
            up = st(pg)
            check(int(up["top"][1:5]) < int(s["top"][1:5]), f"단추 위 휠 = 터미널이 굴러감 ({s['top'][:5]} → {up['top'][:5]})")
            s = up

            # 창 폭이 바뀌어도(다시 접힘) 위를 보는 중이면 그대로 보임
            pg.set_viewport_size({"width": 900, "height": 800})
            pg.wait_for_timeout(400)
            check(st(pg)["shown"] and st(pg)["inside"], "창 폭을 줄여도 보임 · 칸 안")
            pg.set_viewport_size({"width": 1280, "height": 800})
            pg.wait_for_timeout(400)
            wheel(pg, 9000)  # 다시 넓히면 보던 자리가 바닥으로 가는 것은 받침(19df55ad9)도 같다 — 여기서 재지 않고 바닥에서 새로 올라간다
            wheel(pg, -2520)
            s = st(pg)
            check(s["shown"], "바닥에서 다시 올라감 = 보임")

            # 쏟아지는 출력 300줄(30번) — 숨김 속성 변화·보던 줄·조회 수
            pg.evaluate("""() => { const b = document.querySelector('#root .pane[data-sid="3"] .term-jump'); window.__FLIPS = 0; new MutationObserver((m) => (window.__FLIPS += m.length)).observe(b, { attributes: true, childList: true, characterData: true, subtree: true }); }""")
            top0, calls0 = s["top"], pg.evaluate("() => ({ ...window.__CALLS })")
            for k in range(30):
                pg.evaluate("([s, d]) => window.__out(s, d)", [3, b64(lines(400 + k * 10, 410 + k * 10))])
                pg.wait_for_timeout(16)
            pg.wait_for_timeout(200)
            s = st(pg)
            check(s["shown"] and pg.evaluate("window.__FLIPS") == 0, f"출력 300줄 동안 단추 변화 {pg.evaluate('window.__FLIPS')}번(깜빡임 0)")
            check(s["top"] == top0, f"보던 줄 그대로 ({top0[:5]} → {s['top'][:5]})")

            # 초점이 다른 창(1)에 있을 때 눌러도 그대로
            pg.locator('#root .pane[data-sid="1"] .term-host').click(position={"x": 40, "y": 40})
            pg.wait_for_timeout(100)
            f0 = st(pg)
            sent0 = pg.evaluate("window.__CALLS.send_input ?? 0")
            pg.locator('#root .pane[data-sid="3"] .term-jump').click()
            pg.wait_for_timeout(250)
            s = st(pg)
            check(not s["shown"] and s["last"].startswith("L0699"), f"누름 = 맨 아래 + 숨음 ({s['last'][:5]})")
            check(f0["focusSid"] == 1 and s["focusSid"] == 1 and s["paneFocus"] == f0["paneFocus"], f"글쇠 초점 그대로 ({f0['focusSid']} → {s['focusSid']} · {s['paneFocus']})")
            check(pg.evaluate("window.__CALLS.send_input ?? 0") == sent0, "좌석으로 보낸 글 0")
            out(pg, lines(700, 760))
            s = st(pg)
            check(not s["shown"] and s["last"].startswith("L0759"), f"누른 뒤 새 출력을 다시 따라감 ({s['last'][:5]})")

            # 글쇠로 누르기 → 터미널로 초점
            wheel(pg, -2400)
            pg.locator('#root .pane[data-sid="3"] .term-jump').focus()
            pg.keyboard.press("Enter")
            pg.wait_for_timeout(200)
            s = st(pg)
            check(not s["shown"] and s["focusSid"] == 3, f"글쇠(Enter)로 눌러도 맨 아래 · 초점은 그 터미널 ({s['focusSid']})")

            # 대체 화면(전체화면 프로그램) = 지난 줄이 없어 안 보임 · 나오면 다시 판정
            wheel(pg, -2400)
            check(st(pg)["shown"], "대체 화면 앞 = 보임(대조)")
            out(pg, "\x1b[?1049h전체 화면 프로그램")
            check(not st(pg)["shown"], "대체 화면 = 안 보임")
            out(pg, "\x1b[?1049l")
            back = st(pg)
            check(back["shown"] != back["last"].startswith("L0759"), f"대체 화면에서 나온 뒤 = 보는 자리와 맞음 ({back['shown']} · {back['last'][:5]})")
            new = {k: v for k, v in pg.evaluate("() => window.__CALLS").items() if k not in calls0}
            check(not (set(new) - {"send_input", "resize_surface"}), f"단추 때문에 새로 생긴 데몬 조회 종류 0 ({sorted(new)})")
            check(not errs, f"페이지 오류 0 {errs[:2]}")
            pg.context.close()

            print(f"== {engine} 390×700(좁은 화면)")
            pg, errs = page(390, 700)
            out(pg, lines(0, 400))
            wheel(pg, -4000)
            s = st(pg)
            pg.screenshot(path=str(OUT / "3-narrow.png"))
            check(s["shown"] and s["inside"], f"좁은 화면 = 보임 · 칸 안 ({s['w']:.0f}×{s['h']:.0f})")
            check(pg.evaluate("document.documentElement.scrollWidth <= innerWidth"), "가로 넘침 0")
            check(not errs, f"페이지 오류 0 {errs[:2]}")
            br.close()
    finally:
        httpd.shutdown()
    print(f"\n{'실패 ' + str(len(failures)) if failures else 'ALL PASS'} · 그림 {OUT}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
