#!/usr/bin/env python3
"""좁은 창 접기 게이트 — TICKET=cysr1130-vendpack-1230 S1(수동 실행 — CI 미배선).

실제 번들 + __TAURI__ 대역. 한 묶음(탭 없음)에 master + cso + 워커 1~8 을 두고 창 폭 1920·2560 에서 좌석마다 자리·크기·글자 칸 수를 잰다.
결과 JSON 을 남긴다: 고치기 전 번들과 고친 번들로 각각 돌려 NARROW_BASE=<앞 결과> 로 견준다(44칸 이상이던 화면 = 자리까지 똑같아야 한다).
단언: 콘솔 오류 0 · 가로 넘침 0 · 좌석 수 그대로 · 저장된 배치(cys-layout-v2)가 접힘 앞뒤 같음 · (NARROW=on) 접힌 화면의 가장 좁은 칸이 앞보다 넓다.
실행: GATE_DIST=<번들> CHROME_PATH=<chrome-headless-shell> <playwright python3> ui/e2e/narrow_gate.py <결과.json> [캡처폴더] [워커 수들] [폭들]
환경: NARROW_MOVE=1 = 움직임 시험을 더함(첫 폭·첫 워커 수) · NARROW_FLAG=0 = 깃발 끔(localStorage cys-narrow-fold=0).
"""
import http.server
import importlib.util
import json
import os
import sys
import threading
from pathlib import Path

spec = importlib.util.spec_from_file_location("sbg", Path(__file__).with_name("statusboard_gate.py"))
sbg = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sbg)
B = sbg.BASE
DIST = os.environ.get("GATE_DIST") or str(sbg.DIST)

JS = r"""
() => ({
  over: document.documentElement.scrollWidth > innerWidth,
  tabs: document.querySelectorAll('#root .group-tab').length,
  layout: localStorage.getItem('cys-layout-v2'),
  ps: [...document.querySelectorAll('#root .pane')].map((p) => {
    const r = p.getBoundingClientRect(), s = p.querySelector('.xterm-screen')?.getBoundingClientRect();
    const m = p.querySelector('.xterm-char-measure-element');
    const cw = m ? m.getBoundingClientRect().width / (m.textContent.length || 1) : 0;
    return { sid: +p.dataset.sid, x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), cols: s && cw ? Math.round(s.width / cw) : null };
  }).sort((a, b) => a.sid - b.sid),
})
"""


def seats(n: int):
    out = [(B, 1, 900, "master", "/u/axdev", "working", "active", False, None, None, 41),
           (B, 2, 901, "cso", "/u/axdev/cso", "waiting", "idle", False, None, None, 23)]
    for i in range(n):
        out.append((B, 10 + i, 931 + i, "worker" if i == 0 else f"worker-{i + 1}", "/u/axdev/site", "working" if i % 2 == 0 else "waiting",
                    "active" if i % 2 == 0 else "idle", False, None, f"일 {i + 1}", 30 + i))
    return [dict(sock=s[0], sid=s[1], no=s[2], role=s[3], cwd=s[4], act=s[5], raw=s[6], approval=s[7], self=s[8], task=s[9], ctx=s[10]) for s in out]


def main() -> int:
    from playwright.sync_api import sync_playwright

    out = Path(sys.argv[1])
    shots = Path(sys.argv[2]) if len(sys.argv) > 2 and sys.argv[2] != "-" else None
    ns = [int(x) for x in sys.argv[3].split(",")] if len(sys.argv) > 3 else list(range(1, 9))
    ws = [int(x) for x in sys.argv[4].split(",")] if len(sys.argv) > 4 else [1920, 2560]
    h = type("Q", (http.server.SimpleHTTPRequestHandler,), {"log_message": lambda *a: None})
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), lambda *a, **kw: h(*a, directory=DIST, **kw))
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    res = {}
    with sync_playwright() as p:
        br = p.chromium.launch(executable_path=os.environ.get("CHROME_PATH"))
        pages = []
        for w in ws:                                    # 한꺼번에 열고 함께 기다린다(하나씩 11초씩 기다리지 않게)
            for n in ns:
                ctx = br.new_context(viewport={"width": w, "height": 1200 if w < 2000 else 1440})
                pg = ctx.new_page()
                errs: list[str] = []
                pg.on("pageerror", lambda e, errs=errs: errs.append(str(e)[:200]))
                pg.on("console", lambda m, errs=errs: errs.append(m.text[:200]) if m.type == "error" else None)
                if os.environ.get("NARROW_FLAG"):
                    pg.add_init_script("localStorage.setItem('cys-narrow-fold', %s)" % json.dumps(os.environ["NARROW_FLAG"]))
                pg.add_init_script(sbg.SHIM.replace("__SEATS__", json.dumps(seats(n))).replace("__DEPTS__", "[]").replace("__BASE__", B))
                pg.goto(f"http://127.0.0.1:{httpd.server_address[1]}/index.html")
                pages.append((w, n, pg, errs))
        pages[-1][2].wait_for_timeout(12000)
        for w, n, pg, errs in pages:
            st = pg.evaluate(JS)
            res[f"{w}/{n}"] = st
            work = [x for x in st["ps"] if x["sid"] >= 10]
            rows = len({x["y"] for x in st["ps"] if x["sid"] != 1})
            sbg.check(len(work) == n and st["tabs"] == 0 and not st["over"] and not errs,
                      f"{w} 워커 {n}: 좌석 {len(work)} · 탭 {st['tabs']} · 줄 {rows} · 마스터 {st['ps'][0]['cols']}칸 · 가장 좁은 칸 {min(x['cols'] or 0 for x in st['ps'] if x['sid'] != 1)}칸 {errs[:2]}")
            if shots:
                shots.mkdir(parents=True, exist_ok=True)
                pg.screenshot(path=str(shots / f"w{n}-{w}.png"))
        if os.environ.get("NARROW_MOVE"):               # 움직임: 워커 4 · 창 폭 2560 → 1920 → 2560 · 마스터 폭 끌기 · 다시 그리기 되풀이 없음
            pos = lambda pg: [(x["sid"], x["x"], x["y"], x["w"], x["h"]) for x in pg.evaluate(JS)["ps"]]
            tree = lambda pg: [w.get("tree") for w in json.loads(pg.evaluate(JS)["layout"])["workspaces"]]
            pg = next(pg for w, n, pg, _ in pages if w == ws[0] and n == ns[0])
            a = pos(pg)
            pg.evaluate("() => { window.__adds = 0; new MutationObserver((m) => { window.__adds += m.length; }).observe(document.getElementById('root'), { childList: true }); }")
            pg.wait_for_timeout(4000)
            sbg.check(pg.evaluate("window.__adds") == 0, f"가만히 4초 = 다시 그리기 {pg.evaluate('window.__adds')}")
            vp = pg.viewport_size
            pg.set_viewport_size({"width": 3840, "height": vp["height"]}); pg.wait_for_timeout(1200)
            wide = len({x[2] for x in pos(pg) if x[0] != 1})
            pg.set_viewport_size(vp); pg.wait_for_timeout(1200)
            b = pos(pg)
            off = max(abs(p - q) for x, y in zip(a, b) for p, q in zip(x, y))
            sbg.check(wide == 1 and off <= 16 and [x[0] for x in a] == [x[0] for x in b], f"창을 넓히면 한 줄({wide}) · 되돌리면 처음 모양(가장 큰 어긋남 {off}px = 글자 두 칸 안 · 받침 번들도 12px 어긋난다)")
            d = pg.evaluate("() => { const r = document.querySelector('#root > .split.row > .divider').getBoundingClientRect(); return [r.left + r.width / 2, r.top + 300]; }")
            t0 = tree(pg)[0]
            pg.mouse.move(*d); pg.mouse.down(); pg.mouse.move(d[0] - 150, d[1], steps=5); pg.mouse.up(); pg.wait_for_timeout(800)
            t1, m1 = tree(pg)[0], pos(pg)[0][3]
            pg.set_viewport_size({"width": vp["width"], "height": vp["height"] - 40}); pg.wait_for_timeout(1200)
            sbg.check(t1["ratio"] < t0["ratio"] and "leftAuto" not in t1 and t1["b"] == t0["b"] and abs(pos(pg)[0][3] - m1) <= 1,
                      f"접힌 화면에서 끈 마스터 폭이 저장되고 남음({t0['ratio']:.3f} → {t1['ratio']:.3f} · 폭 {m1}) · 오른쪽 배치는 그대로")
        br.close()
    httpd.shutdown()
    if os.environ.get("NARROW_BASE"):                    # 고치기 전 결과와 견줌: 44칸 이상이던 화면 = 자리까지 같음 · 아래였으면 접혀서 넓어짐 · 배치 나무는 늘 같음
        base = json.loads(Path(os.environ["NARROW_BASE"]).read_text(encoding="utf-8"))
        cols = lambda s: min(x["cols"] for x in s["ps"] if x["sid"] != 1)
        lines = lambda s: len({x["y"] for x in s["ps"] if x["sid"] != 1})
        tree = lambda s: [w.get("tree") for w in json.loads(s["layout"])["workspaces"]]
        for k, st in res.items():
            b = base[k]
            good = b["ps"] == st["ps"] if cols(b) >= 44 else lines(st) > 1 and cols(st) >= 44
            sbg.check(good and tree(b) == tree(st), f"{k}: 앞 {cols(b)}칸 {lines(b)}줄 → 뒤 {cols(st)}칸 {lines(st)}줄 · 자리 {'같음' if b['ps'] == st['ps'] else '바뀜'} · 저장 배치 {'같음' if tree(b) == tree(st) else '다름'}")
    out.write_text(json.dumps(res, ensure_ascii=False, indent=1), encoding="utf-8")
    print("RESULT:", "PASS" if not sbg.failures else f"FAIL ({len(sbg.failures)})")
    return 0 if not sbg.failures else 1


if __name__ == "__main__":
    sys.exit(main())
