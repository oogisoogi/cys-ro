#!/usr/bin/env python3
"""복원 카드 게이트 — TICKET=cysr1129-ui-1230 (1.1.29 화면의 작은 것 1 · 2 · 5).

실제 번들 + __TAURI__ 대역(tickrec_gate SHIM + chat_gate CHAT_SHIM) + 가짜 시계.
A 대화 화면: 카드가 떠 있어도 예시 단추 3 · 입력칸 · 보내기 · 왼쪽 칸을 덮지 않는다 · 「정하셔야 할 일」 이 카드 맨 위이고 스크롤 없이 보인다 · 끝난 일은 접혀 있고 누르면 펴진다
B 작업 화면: 같은 차례 · 「정하셔야 할 일」 스크롤 없이 보임
C 카드 「닫기」 를 같은 자리에서 두 번 누름 → 두 번째 누름이 밑의 칸 단추에 닿지 않는다(밑에 창의 × 를 둔 최악 자리) · 1초 뒤 누름은 닿는다
D 전체 선택 → 지우기: 대화 화면 입력칸이 빈다(맥 = Meta+A · 윈 = Control+A)
E 대화 화면: 켠 뒤 안내 줄 · 밖에서 들어온 말은 한 줄로(기계가 넣은 글 0) · 대화 기록을 못 찾은 마스터에게 보낸 말이 오래 걸리면 작업 화면으로 가는 단추
F 하얀 바탕: 화면 설정의 단추 한 번 → 작업 화면·대화 화면이 함께 밝아지고(컴퓨터가 어두운 모양이어도) 상단바 안내 글이 읽힌다 · 「처음 색」 으로 되돌아온다
나누어 돌리기: GATE_PARTS=A|B|C|D|E|F(기본 전부)
실행: CHROME_PATH=<chrome-headless-shell> [BRIEF_SHOTS=<그림 폴더>] <playwright python3> ui/e2e/brief_card_gate.py
"""
import http.server
import json
import os
import sys
import threading
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from chat_gate import CHAT_SHIM  # noqa: E402
from tickrec_gate import BASE, CWD, SHIM, seat  # noqa: E402

UI = Path(__file__).resolve().parent.parent
DIST = Path(os.environ["GATE_DIST"]) if os.environ.get("GATE_DIST") else UI / "dist"
SHOTS = Path(os.environ["BRIEF_SHOTS"]) if os.environ.get("BRIEF_SHOTS") else None
T0 = datetime(2026, 12, 17, 7, 31, tzinfo=timezone.utc)

BRIEF = """# 작업기억
## 완료
- 추수감사 행사 안내 페이지를 만들어 올렸습니다
- 교사 모임 일정표를 표로 정리해 문서 폴더에 넣었습니다
- 지난주 주보 PDF 를 두 벌(화면용과 인쇄용)로 나누어 저장했습니다
- 새가족 명단에서 겹친 이름 세 건을 찾아 하나로 합쳤습니다
- 찬양대 연습 시간표를 다음 달 것으로 바꾸었습니다
## 진행 중
- 성탄 발표회 순서지 초안을 쓰고 있습니다(3쪽 가운데 2쪽)
- 겨울 수련회 참가 신청 양식을 다듬고 있습니다
- 예배실 사용 신청을 달력에 옮기고 있습니다
## 결정 필요
- 성탄 발표회 시작 시각을 오후 2시로 할지 3시로 할지 정해 주세요
- 수련회 참가비를 지난해와 같게 둘지 알려 주세요
- 주보 표지 사진 두 장 가운데 하나를 골라 주세요
기록 2026-12-17 16:20
"""

EXTRA = r"""
(() => {
  localStorage.setItem('cys-layout-v2', localStorage.getItem('cys-layout-v2') ?? '{}'); // 첫 기동 아님(카드는 다시 켜졌을 때만)
  const orig = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = (cmd, args) => {
    if (cmd === 'read_text_head') return String(args.path).endsWith('/.cys/pack/round/SESSION_STATE.md') ? Promise.resolve(__BRIEF__) : Promise.reject(new Error('없음'));
    return orig(cmd, args);
  };
})();
"""

failures = []
PARTS = os.environ.get("GATE_PARTS", "ABCDEF")  # 나누어 동시에 돌릴 때(예: GATE_PARTS=A)


def check(c, m):
    print(("  ok   " if c else "  FAIL ") + m)
    if not c:
        failures.append(m)


# 두 사각형이 겹치는 넓이 · 가운데를 누르면 무엇이 눌리는지
COVER = """() => {
  const card = document.getElementById('restore-brief');
  if (!card) return null;
  const c = card.getBoundingClientRect();
  const hit = (sel) => [...document.querySelectorAll(sel)].filter((e) => e.getBoundingClientRect().width > 0).map((e) => {
    const r = e.getBoundingClientRect();
    const w = Math.min(c.right, r.right) - Math.max(c.left, r.left), h = Math.min(c.bottom, r.bottom) - Math.max(c.top, r.top);
    return { t: (e.textContent || e.className).trim().slice(0, 24), over: Math.round(Math.max(0, w) * Math.max(0, h)), top: Math.round(r.top), bottom: Math.round(r.bottom) };
  });
  const heads = [...card.querySelectorAll('.rb-head')].map((e) => e.textContent.trim());
  const dh = [...card.querySelectorAll('.rb-head')].find((e) => e.textContent.includes('정하셔야 할 일'));
  const ul = dh ? (dh.nextElementSibling ?? dh) : null;
  const row = card.querySelector('.rb-row').getBoundingClientRect();
  const u = ul ? ul.getBoundingClientRect() : null;
  const log = document.querySelector('.cv-log')?.getBoundingClientRect();
  return { card: [c.left, c.top, c.right, c.bottom].map(Math.round), heads,
    decideSeen: !!u && u.top >= c.top && u.bottom <= (row.top > u.top ? Math.min(c.bottom, row.top) : c.bottom) + 1,
    ex: hit('.cv-ex-btn'), title: hit('.cv-empty-title'), input: hit('.cv-form'), rail: hit('.cv-rail'), log: log ? [Math.round(log.top), Math.round(log.bottom)] : null,
    fold: (() => { const d = card.querySelector('details'); return d ? { open: d.open, sum: d.querySelector('summary').textContent } : null; })() };
}"""


def main():
    from playwright.sync_api import sync_playwright

    h = type("Q", (http.server.SimpleHTTPRequestHandler,), {"log_message": lambda *a: None})
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), lambda *a, **kw: h(*a, directory=str(DIST), **kw))
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{httpd.server_address[1]}/index.html"
    shim = SHIM.replace("__BASE__", BASE).replace("__CWD__", CWD)
    extra = EXTRA.replace("__BRIEF__", json.dumps(BRIEF, ensure_ascii=False))
    with sync_playwright() as p:
        engine = os.environ.get("GATE_ENGINE", "chromium")
        exe = os.environ.get("CHROME_PATH")
        br = getattr(p, engine).launch(**({"executable_path": exe} if exe and engine == "chromium" else {}))

        def page(w, hgt, chat, init="", **opts):
            ctx = br.new_context(viewport={"width": w, "height": hgt}, **opts)
            ctx.clock.install(time=T0)
            ctx.clock.pause_at(datetime(2026, 12, 17, 7, 31, 1, tzinfo=timezone.utc))
            pg = ctx.new_page()
            errs = []
            pg.on("pageerror", lambda e: errs.append(str(e)[:200]))
            pg.add_init_script(shim)
            pg.add_init_script(CHAT_SHIM)
            pg.add_init_script(extra)
            if init:
                pg.add_init_script(init)
            pg.set_default_timeout(4_000)  # 못 찾으면 바로 붉게(기본 30초를 기다리지 않음)
            pg.goto(url)
            pg.evaluate(f"() => {{ window.__SEATS.push({seat(BASE, 1, 'master')}, {seat(BASE, 2, 'cso')}, {seat(BASE, 3, 'worker-1')}); }}")
            pg.clock.run_for(9_000)
            if chat:  # 카드는 유예 15초 뒤에 뜬다 → 그 앞에 대화 화면으로
                pg.click("#view-switch button[data-view=chat]")
            pg.clock.run_for(15_000)
            return ctx, pg, errs

        def shot(pg, name):
            if SHOTS:
                SHOTS.mkdir(parents=True, exist_ok=True)
                pg.screenshot(path=str(SHOTS / f"{name}.png"))

        for w, hgt in ((1280, 720), (1093, 614), (760, 720)) if "A" in PARTS else ():
            print(f"== A 대화 화면 {w}×{hgt}")
            ctx, pg, errs = page(w, hgt, True)
            c = pg.evaluate(COVER)
            shot(pg, f"chat-{w}")
            check(c is not None, "카드가 떴다")
            if c:
                check(c["heads"][:1] == ["정하셔야 할 일"], f"맨 위 = 정하셔야 할 일 {c['heads']}")
                check(c["decideSeen"], f"정할 일이 스크롤 없이 보임 · 카드 {c['card']}")
                for k, name in (("ex", "예시 단추"), ("title", "빈 화면 제목"), ("input", "입력칸"), ("rail", "왼쪽 칸")):
                    check(all(x["over"] == 0 for x in c[k]), f"{name} 가림 0 {[(x['t'], x['over']) for x in c[k]]}")
                check(len(c["ex"]) == 3, "예시 단추 3")
                if w == 1280:
                    check(all(x["top"] >= c["log"][0] - 1 and x["bottom"] <= c["log"][1] + 1 for x in c["ex"]), f"예시 단추가 스크롤 없이 보임 · 대화 칸 {c['log']} · 단추 {[(x['top'], x['bottom']) for x in c['ex']]}")
                check(c["fold"] is not None and c["fold"]["open"] is False and "끝난 일" in c["fold"]["sum"], f"끝난 일은 접힘 {c['fold']}")
                if c["fold"]:
                    pg.click("#restore-brief summary")
                    check(pg.evaluate("() => document.querySelector('#restore-brief details').open"), "누르면 펴짐")
            check(errs == [], f"오류 0 {errs}")
            ctx.close()

        for w, hgt in ((1280, 720), (1093, 614)) if "B" in PARTS else ():
            print(f"== B 작업 화면 {w}×{hgt}")
            ctx, pg, errs = page(w, hgt, False)
            c = pg.evaluate(COVER)
            shot(pg, f"work-{w}")
            check(c is not None and c["heads"][:1] == ["정하셔야 할 일"] and c["decideSeen"], f"정할 일이 맨 위 · 스크롤 없이 보임 {c and (c['heads'], c['card'])}")
            check(errs == [], f"오류 0 {errs}")
            ctx.close()

        for chat in (False, True) if "C" in PARTS else ():
            print(f"== C 닫기 두 번 누름 · {'대화' if chat else '작업'} 화면")
            ctx, pg, errs = page(1280, 720, chat)
            b = pg.evaluate("() => { const r = document.querySelector('#restore-brief .rb-close').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }")
            # 카드 「닫기」 바로 밑에 눌리면 안 되는 단추가 있는 최악 자리(윈 실기 k3-03.png = 칸의 ×)
            pg.evaluate("""([x, y]) => { const d = document.createElement('button'); d.id = 'under'; d.style.cssText = `position:fixed;left:${x - 20}px;top:${y - 20}px;width:40px;height:40px;z-index:10`;
                window.__under = []; for (const t of ['pointerdown', 'mousedown', 'click', 'dblclick']) d.addEventListener(t, () => window.__under.push(t)); document.body.append(d); }""", b)
            pg.mouse.click(*b)
            gone = pg.evaluate("() => !document.getElementById('restore-brief')")
            pg.clock.run_for(150)
            pg.mouse.click(*b)
            pg.clock.run_for(200)
            pg.mouse.click(*b)
            check(gone and pg.evaluate("() => window.__under") == [], f"사라진 직후 누름 둘이 밑에 닿지 않음 {pg.evaluate('() => window.__under')}")
            pg.clock.run_for(1_000)
            pg.mouse.click(*b)
            check("click" in pg.evaluate("() => window.__under"), "1초 뒤 누름은 닿음(막이 남지 않음)")
            # 막이 서 있는 동안 창 크기가 바뀌고 카드가 다시 떠도 막은 남지 않는다(다시 뜬 카드의 「닫기」 도 바로 눌린다)
            ctx.close()
            ctx, pg, errs2 = page(1280, 720, chat)
            pg.evaluate("() => { window.__card = document.getElementById('restore-brief'); }")
            pg.click("#restore-brief .rb-close")
            up = pg.evaluate("() => document.querySelectorAll('.ghost-click-veil').length")
            pg.set_viewport_size({"width": 900, "height": 620})
            pg.evaluate("() => document.body.append(window.__card)")
            pg.clock.run_for(200)
            pg.click("#restore-brief .rb-close")
            again = pg.evaluate("() => !document.getElementById('restore-brief')")
            pg.clock.run_for(900)
            left = pg.evaluate("() => document.querySelectorAll('.ghost-click-veil').length")
            check(up == 1 and again and left == 0, f"막이 선 동안 창 크기 바뀜 + 카드 다시 뜸 → 다시 닫힘 · 남은 막 0 {up} {again} {left}")
            check(errs + errs2 == [], f"오류 0 {errs + errs2}")
            ctx.close()

        if "D" in PARTS:
            print("== D 전체 선택 → 지우기 · 대화 화면 입력칸")
            ctx, pg, errs = page(1280, 720, True)
            mod = "Meta" if sys.platform == "darwin" else "Control"
            pg.fill(".cv-input", "첫 줄\n둘째 줄\n셋째 줄")
            pg.press(".cv-input", f"{mod}+a")
            pg.press(".cv-input", "Backspace")
            check(pg.input_value(".cv-input") == "", f"{mod}+A → 지우기 = 빈 칸 {pg.input_value('.cv-input')!r}")
            ctx.close()
        if "E" in PARTS:
            print("== E 대화 화면의 빈 줄 · 밖에서 들어온 말 · 기록 없음")
            ctx, pg, errs = page(1280, 720, True)
            live = pg.text_content(".cv-live")
            check("앱을 켠 뒤" in live and "작업 화면에 있어요" in live and "아직 보낸 말 없음" not in live, f"켠 뒤 안내 {live!r}")
            pg.click("#restore-brief .rb-close")
            pg.click("#view-switch button[data-view=work]")  # 작업 화면에서 말하고 돌아온다
            pg.clock.run_for(500)
            pg.evaluate("""() => { const ts = (s) => new Date(Date.now() + s * 1000).toISOString();
                window.__CHAT.file.push({ uuid: 'w1', parent: null, role: 'user', text: '작업 화면에서 친 말이에요', ts: ts(0) },
                  { uuid: 'w2', parent: 'w1', role: 'assistant', text: '네, 알겠습니다.', ts: ts(1) },
                  { uuid: 'w3', parent: 'w2', role: 'user', text: '[DRAIN] 지금 저장하세요', ts: ts(2) }); }""")
            pg.click("#view-switch button[data-view=chat]")
            pg.clock.run_for(7_000)
            got = pg.evaluate("() => [...document.querySelectorAll('.cv-log > li')].map((l) => l.className.split(' ').slice(0, 2).join('.') + '|' + l.textContent.slice(0, 60))")
            check(len(got) == 2 and "cv-outside" in got[0] and "작업 화면에서 친 말이에요" in got[0] and "알겠습니다" in got[1], f"밖에서 들어온 말 1줄 → 마스터 답 · 기계 글 0 {got}")
            shot(pg, "chat-outside")
            ctx.close()
            ctx, pg, errs2 = page(1280, 720, True, init="""(() => { const o = window.__TAURI__.core.invoke; window.__TAURI__.core.invoke = (c, a) => (c.startsWith('chat_transcript') ? Promise.resolve({ status: 'unknown', why: 'no_session' }) : o(c, a)); })()""")
            pg.click("#restore-brief .rb-close")
            pg.fill(".cv-input", "안녕하세요")
            pg.press(".cv-input", "Enter")
            pg.clock.run_for(20_000)
            early = pg.evaluate("() => document.querySelectorAll('.cv-norecord').length")
            for _ in range(5):
                pg.clock.run_for(25_000)
            late = pg.evaluate("() => ({ step: document.querySelector('.cv-me .cv-step')?.textContent, note: document.querySelector('.cv-norecord')?.textContent ?? null, btn: document.querySelectorAll('.cv-me .cv-towork').length })")
            check(early == 0 and late["note"] is not None and "작업 화면" in late["note"] and late["btn"] == 1, f"기록 없음 = 오래 걸릴 때만 안내와 단추 1 {early} {late}")
            shot(pg, "chat-norecord")
            pg.click(".cv-me .cv-towork")
            pg.clock.run_for(500)
            check(pg.evaluate("() => getComputedStyle(document.getElementById('body-row')).display") != "none", "단추 = 작업 화면으로")
            check(errs + errs2 == [], f"오류 0 {errs + errs2}")
            ctx.close()

        if "F" in PARTS:
            print("== F 하얀 바탕(컴퓨터는 어두운 모양)")
            ctx, pg, errs = page(1280, 720, False, color_scheme="dark")
            pg.click("#restore-brief .rb-close")
            pg.clock.run_for(1_000)
            look = """() => { const lum = (s) => { const v = s.match(/[\\d.]+/g).slice(0, 3).map((x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }); return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]; };
                const con = (a, b) => { const x = lum(a), y = lum(b); return Math.round(((Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)) * 100) / 100; };
                const bar = getComputedStyle(document.getElementById('topbar')).backgroundColor, host = document.getElementById('view-switch');
                const p = (cls, tag) => { const e = document.createElement(tag); e.className = cls; e.textContent = '가'; host.append(e); const c = getComputedStyle(e).color; e.remove(); return con(c, bar); };
                const root = getComputedStyle(document.documentElement);
                return { theme: document.documentElement.dataset.theme ?? null, bg: root.getPropertyValue('--bg').trim(), cv: root.getPropertyValue('--cv-bg').trim(), hint: p('vs-hint', 'div'), band: p('vs-band', 'div') }; }"""
            a = pg.evaluate(look)
            check(a["theme"] is None and a["cv"] == "#15181e" and a["hint"] >= 4.5 and a["band"] >= 4.5, f"처음 = 어두움 {a}")
            pg.click("#btn-theme")
            pg.clock.run_for(100)
            shot(pg, "settings")
            pop = pg.evaluate("() => { const r = document.getElementById('theme-pop').getBoundingClientRect(); return [Math.round(r.left), Math.round(r.right), innerWidth]; }")
            check(pop[0] >= 0 and pop[1] <= pop[2], f"화면 설정 창이 창 안에 다 보임 {pop}")
            pg.click("#theme-pop button:text-is('하얀 바탕')")
            pg.clock.run_for(200)
            b = pg.evaluate(look)
            check(b["theme"] == "light" and b["bg"] == "#ffffff" and b["cv"] == "#ffffff" and b["hint"] >= 4.5 and b["band"] >= 4.5, f"하얀 바탕 = 두 화면 모두 · 상단바 글 대비 4.5 이상 {b}")
            check(pg.input_value("#theme-pop input[type=color]") == "#ffffff", "색 네모도 흰색")
            shot(pg, "white-work")
            pg.click("#theme-pop button:text-is('처음 색')")
            pg.clock.run_for(100)
            check(pg.evaluate(look) == a, "처음 색 = 처음과 같음")
            pg.click("#theme-pop button:text-is('하얀 바탕')")
            pg.keyboard.press("Escape")
            pg.click("#view-switch button[data-view=chat]")
            pg.clock.run_for(1_000)
            c = pg.evaluate("() => [getComputedStyle(document.getElementById('view-host')).backgroundColor, getComputedStyle(document.getElementById('topbar')).backgroundColor]")
            check(c == ["rgb(255, 255, 255)"] * 2, f"대화 화면도 흰 바탕 {c}")
            shot(pg, "white-chat")
            check(errs == [], f"오류 0 {errs}")
            ctx.close()
        br.close()
    httpd.shutdown()
    print(f"\n{'RED' if failures else 'GREEN'} — 실패 {len(failures)}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
