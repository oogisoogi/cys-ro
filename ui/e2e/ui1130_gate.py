#!/usr/bin/env python3
"""1.1.30 화면 묶음 6 · 7 · 8 · 11 게이트 — TICKET=cysr1130-ui-1230 (수동 실행 — CI 미배선).

실제 번들 + __TAURI__ 대역(tickrec_gate SHIM + chat_gate CHAT_SHIM + confirm_gate CONFIRM_SHIM) + 가짜 시계. 누르기 = playwright 실제 마우스.
A 본부 마스터 멈춤 알림: 59초에도 있음 · 누르면 대화 화면 + 「마스터 다시 켜기」 띠 · 고른 화면 기억(cys-view) 0 · 부서 사건 = 9초 뒤 없음
B 말풍선: 화면에 그려진 글마다 대비 4.5 위(밝은 · 어두운 모양 · 과정 목록 펼침) · 이름표 색
C 낮은 창(534): 두 줄 알림이 안 잘림 · 긴 물음에서도 「대화에서 답하기」 가 보임
D 내 말풍선에서 고른 글이 조회 세 번(9초) 뒤에도 남음
E 대화 화면에서 파일 목록이 보이고 닫힘 · 작업 화면에서는 제자리
F 피드백 창: 두 줄이 보이고 폭 360 에서 가로 넘침 0
G 윈도우 Ctrl+C: 복사되면 알림 한 장(연달아 복사해도 한 장)
H 화면 설정: 첫 줄 = 배경색 · 둘째 줄 = 터미널 글자 크기(누르면 그 자리에서 바뀌고 저장) · 컨트롤 센터 열기 = 구획 끝
환경: GATE_DIST=<번들> · GATE_SHOT=<그림 폴더> · GATE_PARTS=A,B,…
실행: CHROME_PATH=<chrome-headless-shell> <playwright python3> ui/e2e/ui1130_gate.py
"""
import http.server
import json
import os
import sys
import threading
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from tickrec_gate import BASE, CWD, SHIM, seat  # noqa: E402
from chat_gate import CHAT_SHIM, T0  # noqa: E402
from confirm_gate import CONFIRM_SHIM  # noqa: E402

UI = Path(__file__).resolve().parent.parent
DIST = Path(os.environ["GATE_DIST"]) if os.environ.get("GATE_DIST") else UI / "dist"
SHOT = os.environ.get("GATE_SHOT")
PARTS = set((os.environ.get("GATE_PARTS") or "A,B,C,D,E,F,G,H").split(","))
WIN_UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36 Edg/140.0"
failures: list[str] = []


def check(c: bool, m: str) -> None:
    print(("  ok   " if c else "  FAIL ") + m, flush=True)
    if not c:
        failures.append(m)


# 화면에 그려진 글자의 대비 = 글자색(조상 opacity 를 곱함) ↔ 뒤에 깔린 첫 불투명 바탕
CONTRAST = r"""(sel) => {
  const cv = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const rgba = (c) => { cv.clearRect(0, 0, 1, 1); cv.fillStyle = c; cv.fillRect(0, 0, 1, 1); const d = cv.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
  const lum = (c) => { const v = c.slice(0, 3).map((x) => x / 255).map((x) => (x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4)); return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]; };
  const out = [];
  for (const root of document.querySelectorAll(sel)) for (const e of [root, ...root.querySelectorAll('*')]) {
    const own = [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
    if (!own || !e.offsetParent) continue;
    let bg = null, op = 1;
    for (let p = e; p; p = p.parentElement) { const s = getComputedStyle(p); op *= Number(s.opacity); if (!bg) { const b = rgba(s.backgroundColor); if (b[3] > 0.99) bg = b; } }
    bg = bg ?? [255, 255, 255, 1];
    const f = rgba(getComputedStyle(e).color); const a = f[3] * op; const m = f.slice(0, 3).map((x, i) => x * a + bg[i] * (1 - a));
    const [x, y] = [lum(m), lum(bg)].sort((p, q) => q - p);
    out.push([e.className || e.tagName, Math.round((x + 0.05) / (y + 0.05) * 100) / 100, e.textContent.trim().slice(0, 14)]);
  }
  return out;
}"""


def main() -> int:
    from playwright.sync_api import sync_playwright

    h = type("Q", (http.server.SimpleHTTPRequestHandler,), {"log_message": lambda *a: None})
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), lambda *a, **kw: h(*a, directory=str(DIST), **kw))
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{httpd.server_address[1]}/index.html"
    shim = SHIM.replace("__BASE__", BASE).replace("__CWD__", CWD)
    with sync_playwright() as p:
        exe = os.environ.get("CHROME_PATH")
        br = p.chromium.launch(executable_path=exe) if exe else p.chromium.launch()

        def page(w=1280, hgt=720, scheme="light", chat=True, ua=None):
            ctx = br.new_context(viewport={"width": w, "height": hgt}, color_scheme=scheme, **({"user_agent": ua} if ua else {}))
            ctx.clock.install(time=T0)
            ctx.clock.pause_at(datetime(2026, 11, 17, 10, 0, 1, tzinfo=timezone.utc))
            pg = ctx.new_page()
            errs: list[str] = []
            pg.on("pageerror", lambda e: errs.append(str(e)[:200]))
            for s in (shim, CHAT_SHIM, CONFIRM_SHIM):
                pg.add_init_script(s)
            pg.goto(url)
            pg.clock.run_for(9_000)
            pg.evaluate(f"() => {{ window.__SEATS.push({seat(BASE, 1, 'master')}, {seat(BASE, 2, 'worker')}); }}")
            pg.clock.run_for(6_000)
            if chat:
                pg.click("#view-switch button[data-view=chat]")
                pg.clock.run_for(3_200)
            return ctx, pg, errs

        def shot(pg, name: str) -> None:
            if SHOT:
                Path(SHOT).mkdir(parents=True, exist_ok=True)
                pg.evaluate("() => document.getAnimations().forEach((x) => { try { x.finish(); } catch {} })")
                pg.screenshot(path=f"{SHOT}/{name}.png")

        def reply(pg, uuid: str, text: str) -> None:
            pg.evaluate("([u, t]) => { const C = window.__CHAT; C.file.push({ uuid: u, parent: null, role: 'assistant', text: t, ts: new Date(Date.now()).toISOString() }); C.master.idle_secs = 0; }", [uuid, text])
            pg.clock.run_for(3_100)
            pg.evaluate("() => { window.__CHAT.master.idle_secs = 999; }")
            pg.clock.run_for(3_100)

        def say(pg, text: str) -> None:
            pg.fill(".cv-input", text)
            pg.press(".cv-input", "Enter")
            pg.clock.run_for(600)

        def dead(pg, slug: str, **extra) -> None:
            pg.evaluate("(e) => window.__emit('daemon-event', e)", {"name": "master.deadman", "category": "alert", "surface_id": 1, "socket_slug": slug,
                        "payload": {"role": "master", "axis": "agent_dead", "reason": "agent process dead", "surface_ref": "surface:1"}, **extra})
            pg.clock.run_for(300)

        toasts = lambda pg: pg.evaluate("() => [...document.querySelectorAll('#toasts .toast')].map((t) => t.querySelector('.toast-name').textContent)")  # noqa: E731
        cur = lambda pg: pg.evaluate("() => document.querySelector('#view-switch button[aria-pressed=true]')?.dataset.view")  # noqa: E731

        if "A" in PARTS:
            print("== A 본부 마스터 멈춤 알림")
            for w, hgt in ((1280, 720), (360, 534)):
                ctx, pg, errs = page(w, hgt, chat=False)
                pg.evaluate("() => { window.__SEATS.find((s) => s.sid === 1).dead = true; window.__CHAT.master.agent_alive = false; window.__CHAT.master.agent = 'claude'; window.__CHAT.master.agent_seen = true; }")
                dead(pg, "base")
                shot(pg, f"A-toast-{w}x{hgt}")
                pg.clock.run_for(55_000)
                n = [t for t in toasts(pg) if "총괄 창 응답 없음" in t]
                check(len(n) == 1, f"{w}×{hgt} 55초 뒤에도 알림 1장 {toasts(pg)}")
                if n:
                    pg.click("#toasts .toast:has-text('총괄 창 응답 없음') .toast-detail")
                    pg.clock.run_for(3_500)
                btn = pg.evaluate("() => { const b = document.querySelector('.cvr-btn[data-act=restart]'); const r = b?.getBoundingClientRect(); return b && b.offsetParent ? [b.textContent, Math.round(r.top), Math.round(r.bottom)] : null; }")
                check(cur(pg) == "chat" and btn is not None and btn[2] <= hgt, f"{w}×{hgt} 누르면 대화 화면 · 「마스터 다시 켜기」 가 화면 안 {cur(pg)} {btn}")
                check(pg.evaluate("() => localStorage.getItem('cys-view')") is None, f"{w}×{hgt} 고른 화면 기억 0")
                check(not [t for t in toasts(pg) if "총괄 창 응답 없음" in t], "누른 알림은 거둠")
                shot(pg, f"A-chat-{w}x{hgt}")
                check(not errs, f"페이지 오류 0 {errs}")
                ctx.close()
            ctx, pg, errs = page(chat=False)
            dead(pg, "dept-5", source_socket="/tmp/dept-5.sock")
            one = len(toasts(pg))
            pg.clock.run_for(9_000)
            check(one == 1 and toasts(pg) == [], f"부서 마스터 사건 = 9초 뒤 없음(종전 그대로) {one} → {toasts(pg)}")
            ctx.close()

        if "B" in PARTS:
            print("== B 말풍선 대비")
            for scheme in ("light", "dark"):
                for w, hgt in ((1280, 720), (360, 720)):
                    ctx, pg, errs = page(w, hgt, scheme)
                    say(pg, "금요일 배포 준비가 어디까지 됐는지 알려 주세요")
                    reply(pg, "a1", "시험은 모두 끝났고, 설명서 두 쪽이 남았어요.\n\n- 시험 41개 통과\n- 설명서는 오늘 안에 마칩니다")
                    say(pg, "설명서가 끝나면 저에게 먼저 보여 주세요")
                    pg.clock.run_for(1_500)
                    rows = pg.evaluate(CONTRAST, ".cv-me, .cv-master")
                    bad = [r for r in rows if r[1] < 4.5]
                    check(len(rows) >= 6 and not bad, f"{scheme} {w} 글 {len(rows)}개 · 가장 낮은 대비 {min(r[1] for r in rows)} · 4.5 밑 {bad}")
                    who = [r for r in rows if r[0] == "cv-who"]
                    fw = pg.evaluate("() => getComputedStyle(document.querySelector('.cv-who')).fontWeight")
                    check(bool(who) and fw == "700", f"{scheme} {w} 이름표 굵기 {fw} · 대비 {who[:1]}")
                    shot(pg, f"B-{scheme}-{w}")
                    ctx.close()

        if "C" in PARTS:
            print("== C 낮은 창")
            for w in (1280, 360):
                ctx, pg, errs = page(w, 534)
                reply(pg, "a1", "⟪확인 요청: " + "금요일 배포를 다음 주로 미뤄도 될까요? 아직 확인하지 못한 것이 남아 있어 하루를 더 쓰는 편이 안전해 보여요. " * 7 + "⟫")
                v = pg.evaluate("""() => { const b = document.querySelector('.cvb-answer'), k = document.querySelector('.cv-band').getBoundingClientRect(), r = b.getBoundingClientRect();
                    const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return { top: Math.round(r.top), bottom: Math.round(r.bottom), band: [Math.round(k.top), Math.round(k.bottom)], hit: at === b, under: (() => { const u = document.elementFromPoint(k.left + 60, k.bottom - 5); return u?.className ?? ''; })() }; }""")
                check("cvb-text" not in v["under"], f"{w}×534 단추 아래로 물음 글이 비치지 않음 {v['under']}")
                check(v["hit"] and v["bottom"] <= v["band"][1], f"{w}×534 긴 물음 — 「대화에서 답하기」 가 띠 안에 보이고 눌림 {v}")
                shot(pg, f"C-band-{w}x534")
                pg.evaluate("(e) => window.__emit('daemon-event', e)", {"name": "agent.exited", "category": "agent", "surface_id": 2, "socket_slug": "base", "payload": {"role": "worker", "surface_ref": "surface:2"}})
                pg.clock.run_for(300)
                pg.evaluate("() => document.getAnimations().forEach((x) => { try { x.finish(); } catch {} })")  # 떠오르는 움직임(8px)이 끝난 자리로 잰다
                t = pg.evaluate("() => { const b = document.getElementById('toasts'); const r = b.getBoundingClientRect(); const s = document.querySelector('.cv-send').getBoundingClientRect(); return { sh: b.scrollHeight, ch: b.clientHeight, bottom: Math.round(r.bottom), send: Math.round(s.top) }; }")
                check(t["sh"] <= t["ch"] and t["bottom"] <= t["send"], f"{w}×534 알림 한 장이 안 잘리고 보내기를 안 덮음 {t}")
                shot(pg, f"C-toast-{w}x534")
                ctx.close()

        if "D" in PARTS:
            print("== D 내 말풍선에서 고른 글")
            ctx, pg, errs = page()
            say(pg, "이 문장을 끌어 골라 복사하려고 해요")
            box = pg.locator(".cv-me .cv-text").bounding_box()
            pg.mouse.move(box["x"] + 2, box["y"] + box["height"] / 2)
            pg.mouse.down()
            pg.mouse.move(box["x"] + box["width"] - 4, box["y"] + box["height"] / 2, steps=5)
            pg.mouse.up()
            before = pg.evaluate("() => String(getSelection())")
            pg.clock.run_for(9_500)
            after = pg.evaluate("() => String(getSelection())")
            check(len(before) > 5 and after == before, f"고른 글이 9.5초 뒤에도 같음 「{before}」 → 「{after}」")
            ctx.close()

        if "E" in PARTS:
            print("== E 대화 화면의 파일 목록")
            for w, hgt in ((1280, 720), (360, 534)):
                ctx, pg, errs = page(w, hgt)
                pg.evaluate("""() => { const prev = window.__TAURI__.core.invoke; window.__TAURI__.core.invoke = (c, a) => c === 'list_dir' ? Promise.resolve([{ name: 'docs', is_dir: true }, { name: '보고서.md', is_dir: false }]) : prev(c, a); }""")
                pg.evaluate("() => document.getElementById('btn-files').click()")
                pg.clock.run_for(3_500)
                f = pg.evaluate("""() => { const e = document.getElementById('ft-panel'), r = e.getBoundingClientRect(); const at = document.elementFromPoint(r.left + r.width / 2, r.top + 60);
                    return { w: Math.round(r.width), h: Math.round(r.height), top: e.contains(at), rows: [...e.querySelectorAll('.ft-row')].map((x) => x.textContent) }; }""")
                check(f["w"] >= 200 and f["top"] and any("보고서" in r for r in f["rows"]), f"{w}×{hgt} 파일 목록이 맨 앞에 보임 {f}")
                shot(pg, f"E-files-{w}x{hgt}")
                if f["w"]:
                    pg.click("#btn-ft-close")
                    pg.evaluate("() => document.getElementById('btn-files').click()")
                pg.evaluate("() => document.querySelector('#view-switch button[data-view=work]').click()")
                pg.clock.run_for(500)
                g = pg.evaluate("() => { const e = document.getElementById('ft-panel'); return [e.parentElement.id, e.nextElementSibling?.id, getComputedStyle(e).position, e.offsetWidth]; }")
                check(g[:3] == ["body-row", "root", "static"] and g[3] > 0, f"{w}×{hgt} 작업 화면 = 제자리 {g}")
                check(not errs, f"페이지 오류 0 {errs}")
                ctx.close()

        if "F" in PARTS:
            print("== F 피드백 창")
            for w, hgt, scheme in ((1280, 720, "light"), (360, 534, "dark")):
                ctx, pg, errs = page(w, hgt, scheme, chat=False)
                pg.evaluate("""() => { const prev = window.__TAURI__.core.invoke; window.__TAURI__.core.invoke = (c, a) => c === 'feedback_new_draft' ? Promise.resolve({ id: 'd1', capture_supported: true }) : prev(c, a); }""")
                pg.evaluate("() => document.getElementById('btn-feedback').click()")
                pg.clock.run_for(500)
                m = pg.evaluate("""() => { const e = document.querySelector('.feedback-modal'); return { t: e.textContent.includes('만든 운영팀이 읽는 자리예요'), ph: e.querySelector('.fb-contact').placeholder, over: e.scrollWidth - e.clientWidth }; }""")
                check(m["t"] and m["ph"] == "비워 두시면 답을 드릴 수 없어요" and m["over"] <= 0, f"{w}×{hgt} 두 줄 · 가로 넘침 0 {m}")
                rows = pg.evaluate(CONTRAST, ".fb-who")
                check(bool(rows) and rows[0][1] >= 4.5, f"안내 줄 대비 {rows}")
                shot(pg, f"F-feedback-{w}x{hgt}")
                ctx.close()

        if "G" in PARTS:
            print("== G 윈도우 복사 표시")
            ctx, pg, errs = page(chat=False, ua=WIN_UA)
            pg.evaluate("() => { window.__CLIP = []; Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: (s) => { window.__CLIP.push(s); return Promise.resolve(); } } }); }")
            b64 = "aGVsbG8gd29ybGQgdGVzdCBsaW5lDQo="
            pg.evaluate("(b) => { for (const n of ['sim-out-1']) for (const p of [b, { data: b }, { data_b64: b }]) try { window.__emit(n, p); } catch {} }", b64)
            pg.clock.run_for(500)
            box = pg.locator(".pane .xterm-screen").first.bounding_box()
            for _ in range(2):
                pg.mouse.dblclick(box["x"] + 20, box["y"] + 8)
                pg.keyboard.press("Control+c")
                pg.clock.run_for(300)
            clip = pg.evaluate("() => window.__CLIP")
            n = [t for t in toasts(pg) if t == "복사했어요"]
            check(len(clip) == 2 and len(n) == 1, f"두 번 복사 → 알림 한 장 · 클립보드 {clip} · 알림 {toasts(pg)}")
            shot(pg, "G-copied")
            pg.clock.run_for(8_500)
            check("복사했어요" not in toasts(pg), "8초 뒤 사라짐")
            ctx.close()
        if "H" in PARTS:
            print("== H 화면 설정")
            for w, hgt, chat in ((1280, 720, False), (360, 534, True)):
                ctx, pg, errs = page(w, hgt, "dark" if chat else "light", chat=chat)
                pg.evaluate("() => document.getElementById('btn-theme').click()")
                pg.clock.run_for(300)
                rows = pg.evaluate("() => [...document.querySelectorAll('#theme-pop .theme-pop-row')].filter((r) => r.offsetParent).map((r) => r.textContent.trim())")
                look = next((i for i, r in enumerate(rows) if "컨트롤 센터 열기" in r), -1)
                check(rows[0].startswith("배경색") and rows[1].startswith("터미널 글자 크기") and look > 5 and "왼쪽 목록 글자 크기" in rows[look - 1], f"{w}×{hgt} 줄 차례 {rows[:look + 1]}")
                pg.click("#theme-pop button[aria-label='터미널 글자 확대']")
                pg.click("#theme-pop button[aria-label='터미널 글자 확대']")
                v = pg.evaluate("() => [localStorage.getItem('cys-font-size'), [...document.querySelectorAll('#theme-pop .theme-pop-row')].find((r) => r.textContent.startsWith('터미널 글자 크기')).querySelector('.sp-wsfont-pct').textContent]")
                box = pg.evaluate("() => { const r = document.getElementById('theme-pop').getBoundingClientRect(); return [Math.round(r.left), Math.round(r.right), Math.round(r.bottom)]; }")
                check(v == ["15", "15"], f"{w}×{hgt} A＋ 두 번 = 13 → 15 · 저장 {v}")
                check(box[0] >= 0 and box[1] <= w and box[2] <= hgt, f"{w}×{hgt} 설정 창이 화면 안 {box}")
                shot(pg, f"H-settings-{w}x{hgt}")
                check(not errs, f"페이지 오류 0 {errs}")
                ctx.close()
        br.close()
    httpd.shutdown()
    print(f"FAILURES: {len(failures)}")
    for f in failures:
        print("  - " + f)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
