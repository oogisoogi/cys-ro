#!/usr/bin/env python3
"""좁은 창 접기 — 문턱에서 튀는가 · 접히는 순간 글이 깨지는가 (TICKET=cysr1130-vendpack-1230 · master#70fcf9aa · 수동 실행).

① 창 폭을 문턱 둘레에서 2px 씩 줄였다가 다시 늘리며(사람이 창을 끄는 꼴) 줄 수를 적는다 → 한 방향에서 바뀜은 많아야 한 번이어야 한다.
② 같은 폭에서 가만히 두면 다시 그리기 0.
③ 좌석이 하나씩 늘고 줄 때(1 → 8 → 1) 줄 수가 늘 때 줄지 않고, 줄 때 늘지 않는다 · 같은 좌석 수면 앞뒤 같은 모양.
④ 글이 계속 나오는 좌석의 글을 접힘 앞뒤로 이어 붙여 견준다 — 빠지거나 겹친 줄 0.
실행: GATE_DIST=<번들> CHROME_PATH=<chrome-headless-shell> <playwright python3> ui/e2e/narrow_flicker_gate.py [글자 크기]
"""
import base64
import http.server
import importlib.util
import json
import os
import sys
import threading
from pathlib import Path

spec = importlib.util.spec_from_file_location("ng", Path(__file__).with_name("narrow_gate.py"))
ng = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ng)
check = ng.sbg.check
ROWS = "() => new Set([...document.querySelectorAll('#root .pane')].filter((p) => p.dataset.sid !== '1').map((p) => Math.round(p.getBoundingClientRect().top))).size"
LINES = "(sid) => [...(document.querySelector(`#root .pane[data-sid=\"${sid}\"] .xterm-rows`)?.children ?? [])].map((r) => r.textContent.trimEnd()).filter((x) => x.startsWith('L'))"


def main() -> int:
    from playwright.sync_api import sync_playwright

    h = type("Q", (http.server.SimpleHTTPRequestHandler,), {"log_message": lambda *a: None})
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), lambda *a, **kw: h(*a, directory=ng.DIST, **kw))
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    font = sys.argv[1] if len(sys.argv) > 1 else "13"
    with sync_playwright() as p:
        br = p.chromium.launch(executable_path=os.environ.get("CHROME_PATH"))

        def page(n, w):
            pg = br.new_context(viewport={"width": w, "height": 1200}).new_page()
            shim = ng.sbg.SHIM.replace("__SEATS__", json.dumps(ng.seats(n))).replace("__DEPTS__", "[]").replace("__BASE__", ng.B).replace("const SEATS =", "const SEATS = window.__SEATS =", 1)
            shim = shim.replace("switch (cmd) {", "switch (cmd) { case 'attach_surface': return { output_event: 'sim-out-' + a.surfaceId, exited_event: 'sim-exit-' + a.surfaceId };", 1)
            pg.add_init_script("localStorage.setItem('cys-font-size', '%s');" % font + shim)
            pg.goto(f"http://127.0.0.1:{httpd.server_address[1]}/index.html")
            return pg

        TOP = {'11': 2400, '13': 2700, '17': 3300}.get(font, 2700)
        a, b, c = page(3, TOP), page(1, 2560), page(3, 2560)
        a.wait_for_timeout(12000)
        # ① 문턱 찾기(거칠게) → 그 둘레를 2px 씩
        rows = {}
        for w in range(TOP, TOP - 640, -40):
            a.set_viewport_size({"width": w, "height": 1200}); a.wait_for_timeout(190); rows[w] = a.evaluate(ROWS)
        edge = next((w for w in sorted(rows, reverse=True) if rows[w] > 1), None)
        check(edge is not None and rows[TOP] == 1, f"글자 {font}px: 넓으면 한 줄 · {edge}px 부근에서 접힘")
        if edge:
            down, up = [], []
            for w in range(edge + 50, edge - 40, -2):
                a.set_viewport_size({"width": w, "height": 1200}); a.wait_for_timeout(180); down.append(a.evaluate(ROWS))
            for w in range(edge - 40, edge + 50, 2):
                a.set_viewport_size({"width": w, "height": 1200}); a.wait_for_timeout(180); up.append(a.evaluate(ROWS))
            flips = lambda xs: sum(1 for x, y in zip(xs, xs[1:]) if x != y)
            check(flips(down) == 1 and flips(up) == 1, f"폭을 2px 씩 줄일 때 바뀜 {flips(down)} · 늘릴 때 바뀜 {flips(up)} (줄일 때 {edge + 50 - 2 * down.index(2) if 2 in down else '-'}px · 늘릴 때 {edge - 40 + 2 * up.index(1) if 1 in up else '-'}px)")
            for w in range(edge - 6, edge + 45, 6):
                a.set_viewport_size({"width": w, "height": 1200}); a.wait_for_timeout(300)
                a.evaluate("() => { window.__adds = 0; window.__mo?.disconnect(); window.__mo = new MutationObserver((m) => { window.__adds += m.length; }); window.__mo.observe(document.getElementById('root'), { childList: true }); }")
                a.wait_for_timeout(500)
                if a.evaluate("window.__adds"):
                    check(False, f"{w}px 에서 가만히 있는데 다시 그림 {a.evaluate('window.__adds')}")
                    break
            else:
                check(True, "문턱 둘레 아홉 자리에서 가만히 = 다시 그리기 0")
        # ③ 좌석 늘고 줄기
        seq = []
        allseats = ng.seats(8)
        for n in [2, 3, 4, 5, 6, 7, 8, 7, 6, 5, 4, 3, 2, 1]:
            b.evaluate("([ss, n]) => { window.__SEATS.length = 0; window.__SEATS.push(...ss.filter((s) => s.sid < 10 + n)); }", [allseats, n])
            b.evaluate("() => window.__emit('daemon-event', { name: 'surface.created', payload: {} })")
            for _ in range(24):
                b.wait_for_timeout(250)
                if b.evaluate("() => document.querySelectorAll('#root .pane').length") == n + 2:
                    break
            b.wait_for_timeout(400)
            seq.append((n, b.evaluate("() => document.querySelectorAll('#root .pane').length") - 2, b.evaluate(ROWS)))
        ups, downs = seq[:7], seq[6:]
        check(all(n == m for n, m, _ in seq), f"좌석 수를 따라감 {[(n, m) for n, m, _ in seq if n != m]}")
        check(all(x[2] <= y[2] for x, y in zip(ups, ups[1:])) and all(x[2] >= y[2] for x, y in zip(downs, downs[1:])) and all(dict((n, r) for n, _, r in ups)[n] == r for n, _, r in downs if n > 1),
              f"늘 때 줄 수 {[r for _, _, r in ups]} · 줄 때 {[r for _, _, r in downs]}")
        # ④ 글이 나오는 동안 접고 편다 — 줄 번호가 빠지거나 겹치지 않는가
        i = 0
        for w in (2560, 1920, 2560, 1920):
            c.set_viewport_size({"width": w, "height": 1200})
            for _ in range(20):
                body = "".join("L%04d 글 abc 한글과 영어가 섞인 줄\r\n" % (i + k) for k in range(3)); i += 3
                c.evaluate("([s, d]) => window.__emit('sim-out-' + s, d)", [10, base64.b64encode(body.encode()).decode()])
                c.wait_for_timeout(15)
        c.wait_for_timeout(700)
        got = c.evaluate(LINES, 10); nums = [int(x[1:5]) for x in got]
        whole = all(x.endswith("섞인 줄") for x in got)
        check(len(nums) >= 8 and nums == list(range(nums[0], nums[0] + len(nums))) and nums[-1] == i - 1 and whole and c.evaluate(ROWS) == 2,
              f"글이 나오는 동안 접고 펴기 세 번 = 보이는 줄 {len(nums)}개 이어짐(L{nums[0] if nums else '-'}~L{nums[-1] if nums else '-'} · 끝까지 온전 {whole})")
        br.close()
    httpd.shutdown()
    print("RESULT:", "PASS" if not ng.sbg.failures else f"FAIL ({len(ng.sbg.failures)})")
    return 0 if not ng.sbg.failures else 1


if __name__ == "__main__":
    sys.exit(main())
