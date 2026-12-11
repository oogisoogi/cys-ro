#!/usr/bin/env python3
"""좌석 줄(왼쪽 막대) 게이트 — TICKET=cysr-tabs-sidebar-impl 조각 1b (수동 실행 — CI 미배선).

실제 번들(ui/dist) + __TAURI__ 대역(가짜 데몬 응답)으로 사이드바를 띄워, 좌석 0·1·7 에서
  ① 부서 카드 아래 좌석 줄 수 = 화면 좌석 수(+ 이름 보고자 0)
  ② 상태 모양 = 데몬 값 그대로(작업 중 ● · 대기 ◆ · 막힘 ▲(화면 입력 대기 또는 승인 피드) · 모름 ○)
  ③ 「확인」 꼬리표 = 자기보고 waiting/done 일 때만 · 막힘 = 「승인 창」
  ④ 묶음 머리 = 묶음 2개 이상일 때만(좌석 0·1 = 머리 없음)
  ⑤ 옛 「페인 CTX」 머리 없음
  ⑥ 1920·1280 폭 모두 문서·사이드바 가로 넘침 0 · 콘솔 오류 0
을 단언하고 캡처를 남긴다.
(TICKET=cysr-sidebar-a-plus-1208) 같은 시나리오를 깃발 「왼쪽 목록 간결하게」(localStorage cys-sidebar-calm) 끔·켬 두 번 돈다 —
  끔 = 위 ①~⑥ 종전 단언 그대로 · 켬 = ⑦ 좌석 언제나 한 줄 · 꼬리표 0(알약·굵은 이름) · 멈춘 좌석 맨 위 「멈춤」 칸 ·
  묶음 머리 = 2좌석 이상 묶음만 · CTX = 60% 이상(알약 줄 80%)·고정 좌석 늘 · 줄 누름 = 그 좌석 넓게(종전과 같음).

사전: sh ui/build.sh · playwright(파이썬) + chromium
실행: cys run -- <playwright 있는 python3> ui/e2e/seatrows_gate.py [캡처폴더]   # exit 0 = PASS
"""
import http.server
import json
import os
import sys
import threading
from pathlib import Path

UI = Path(__file__).resolve().parent.parent
DIST = UI / "dist"
def _evidence_dir(*parts: str) -> Path:
    """(s79 · I4) 캡처 기본 자리 = 작업트리 밖(statusboard_gate.evidence_dir 와 같은 규칙 · 이 파일은 그 모듈을 읽지 않아 따로 둠)."""
    import tempfile

    return Path(os.environ.get("GATE_EVIDENCE_DIR") or Path(tempfile.gettempdir()) / "cys-gate-evidence").joinpath(*parts)


OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else _evidence_dir("evidence-tabs-sidebar", "1b")

# 좌석 정의: (sid, display_no, role, cwd, activity_state, raw, approval, self_state, task, ctx)
SCENARIOS = {
    "workers0": [(1, 900, "master", "/Users/x/axdev", "waiting", "idle", False, None, None, 41)],
    "workers1": [
        (1, 900, "master", "/Users/x/axdev", "working", "active", False, None, None, 41),
        (2, 931, "worker", "/Users/x/axdev/site", "waiting", "idle", False, None, None, None),
    ],
    "workers7": [
        (1, 900, "master", "/Users/x/axdev", "working", "active", False, None, None, 41),
        (2, 901, "cso", "/Users/x/axdev/cso", "waiting", "idle", False, None, None, 23),
        (3, 931, "worker", "/Users/x/axdev/site", "working", "active", False, "working", "홈 화면 수정", 38),
        (4, 932, "worker-2", "/Users/x/axdev/site", "waiting", "idle", False, "waiting", "교역자 소개", 47),
        (5, 933, "worker-3", "/Users/x/axdev/site", "working", "active", False, None, "모바일 점검", 29),
        (6, 934, "worker-4", "C:\\Users\\x\\work\\lms", "working", "active", True, None, "6강 발행", 52),
        (7, 935, "worker-5", "C:\\Users\\x\\work\\lms", "waiting_for_input", "permission", False, None, "묶음 머리 수정", 63),
        (8, 936, "worker-6", "/Users/x/axdev/video", "unknown", "unknown", False, None, None, None),  # 관측 없음 + 자기보고 없음 = 모름(○) — 자기보고 working 이 있으면 역할 점과 같이 작업 중이 된다
        (9, 937, "worker-7", "/Users/x/axdev/video", "waiting", "idle", False, "done", "스킬 초안", 84),
    ],
}
# 기대 모양(sid → 모양 · 꼬리표)
EXPECT7 = {  # (1f) 모양 = 역할 점 클래스(act-working 깜박 원 · act-waiting 채운 원 · act-input 마름모 · act-unknown 빈 원)
    "900": ("act-working", None), "901": ("act-waiting", None), "931": ("act-working", None), "932": ("act-waiting", "확인"), "933": ("act-working", None),
    "934": ("act-input", "승인 창"), "935": ("act-input", "승인 창"), "936": ("act-unknown", None), "937": ("act-waiting", "확인"),
}
# (A+) 간결 화면 기대(모양 · 알약 · 굵은 이름 · 줄의 CTX 글) — 모양은 종전과 같고, 꼬리표 대신 알약/굵은 이름 · CTX = 고정 좌석 늘 · 60%+ · 알약 줄은 80%+
EXPECT7_CALM = {
    "900": ("act-working", None, False, "41%"), "901": ("act-waiting", None, False, "23%"),
    "931": ("act-working", None, False, None), "932": ("act-waiting", None, True, None), "933": ("act-working", None, False, None),
    "934": ("act-input", "승인", False, None), "935": ("act-input", "승인", False, None),
    "936": ("act-unknown", None, False, None), "937": ("act-waiting", None, True, "84%"),
}
ORDER7_CALM = ["900", "901", "934", "935", "931", "932", "933", "936", "937"]  # 고정 → 멈춤(승인 창 2) → site → video(lms 는 둘 다 멈춤이라 빠짐)
GROUP7_CALM = {"934": "lms", "935": "lms", "931": "site", "932": "site", "933": "site", "936": "video", "937": "video"}

SHIM = r"""
(() => {
  const SEATS = __SEATS__;
  const listeners = {};
  let seq = 0;
  const act = (s) => s.act === 'unknown'
    ? { state: 'unknown', raw: 'unknown', reason: 'no observation', retained: false }
    : { state: s.act, raw: s.raw, reason: 'sim', retained: false, display_epoch: 'e1', observation_seq: ++seq,
        observed_age_secs: 0.2, last_positive_age_secs: null, stable_age_secs: null, family: 'claude', grammar_revision: null, consecutive_rejections: 0 };
  const row = (s) => ({ surface_id: s.sid, display_no: s.no, title: `${s.no} · Opus · ${s.cwd.split(/[\\/]/).pop()}`, role: s.role,
    cwd: s.cwd, live_cwd: s.cwd, exited: false, agent: 'claude', agent_alive: true,
    usage: s.ctx == null ? null : { ctx_pct: s.ctx, source: 'statusline', updated_at: Date.now() / 1000 }, display_activity: act(s) });
  const respond = (cmd, a) => {
    switch (cmd) {
      case 'daemon_status': return { daemon_pid: 4242, socket_path: '/sandbox/cys.sock', version: '1.1.14', app_version: '1.1.14' };
      case 'app_version': return '1.1.14';
      case 'list_depts': return { depts: {} };
      case 'dept_tombstones': return [];
      case 'fresh_start_check': return { ask: false };
      case 'resolve_list_endpoints': return a.endpoints;
      case 'list_surfaces': return { surfaces: SEATS.map(row) };
      case 'org_status': return { surfaces: SEATS.map((s) => ({ surface_id: s.sid, role: s.role, exited: false, idle_secs: s.act === 'unknown' ? 999 : 1, agent_alive: true,
        usage: row(s).usage, status: s.self || s.task ? { state: s.self ?? 'working', context_pct: null, task: s.task, age_secs: 5 } : null })),
        feed: { pending: SEATS.filter((s) => s.approval).length } };
      case 'feed_list_all': return { sockets: [{ socket: '/sandbox/cys.sock', dept: null, ok: true,
        items: SEATS.filter((s) => s.approval).map((s, i) => ({ request_id: 'r' + i, kind: 'approval', status: 'pending', surface_id: s.sid, title: 't', body: 'b' })) }] };
      case 'usage_named_reporters': return { named: [] };
      // 사용량 칸(사용량 · 7d · 7d·Fable) — 계정 자료가 있으면 그대로 그려져야 한다(1c ②: 좌석 줄 작업으로 칸이 사라지지 않았음을 확인)
      case 'usage_accounts_all': return { accounts: [{ account_id: 'acct-1', label: 'sim@example.com', provider: 'claude', updated_at: Date.now() / 1000,
        rate: [{ label: '7d', used_pct: 86, resets_at: Date.now() / 1000 + 86400, stale: false }] }] };
      case 'attach_surface': return { output_event: 'sim-out-' + a.surfaceId, exited_event: 'sim-exit-' + a.surfaceId };
      default: return null;
    }
  };
  window.__TAURI__ = {
    core: { invoke: (cmd, args) => new Promise((res, rej) => { try { res(respond(cmd, args ?? {})); } catch (e) { rej(e); } }) },
    event: { listen: (name, h) => { (listeners[name] ??= []).push(h); return Promise.resolve(() => {}); } },
  };
})();
"""

JS_STATE = r"""
() => {
  const rows = [...document.querySelectorAll('.ws-seats .ws-seat')].map((r) => ({
    no: r.querySelector('.ws-seat-no')?.textContent, shape: [...(r.querySelector('.ws-seat-dot')?.classList ?? [])].find((c) => c.startsWith('act-')) ?? null,
    tag: r.querySelector('.ws-seat-tag')?.textContent ?? null, name: r.querySelector('.ws-seat-name')?.textContent,
    ctx: r.querySelector('.ws-seat-ctx')?.textContent ?? null, over: r.scrollWidth > r.clientWidth + 1,
    // (A+) 간결 화면 관측 — 알약 · 굵은 이름 · 한 줄(줄 높이 < 글 줄 높이 × 1.9) · 묶음 속성
    pill: r.querySelector('.ws-seat-pill')?.textContent ?? null, unread: r.classList.contains('unread'), group: r.dataset.group ?? null,
    oneLine: (() => { const cs = getComputedStyle(r); const lh = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.4; return r.getBoundingClientRect().height < lh * 1.9; })() }));
  const heads = [...document.querySelectorAll('.ws-seat-group-name')].map((h) => h.textContent);
  const tabs = document.getElementById('ws-tabs');
  // 이름 칸: 다 보이거나(자르지 않음) 최소 6글자 폭(한글 1글자 ≈ 1em) — 1c ①
  const nameShort = [...document.querySelectorAll('.ws-seats .ws-seat-name')].filter((n) => {
    const em = parseFloat(getComputedStyle(n).fontSize);
    return n.scrollWidth > n.clientWidth + 1 && n.clientWidth < 6 * em - 1;
  }).map((n) => n.textContent);
  // 역할 점(창 머리) ↔ 좌석 줄이 같은 값인가 — 1c ④
  const dotOf = (sid) => { const e = document.querySelector(`#root .pane[data-sid="${sid}"] .pane-role-dot`); if (!e) return null;
    for (const [c, v] of [['act-working', 'working'], ['act-waiting', 'idle'], ['act-input', 'blocked'], ['act-unknown', 'unknown'], ['act-stale', 'unknown']]) if (e.classList.contains(c)) return v; return '?'; };
  const mismatch = [...document.querySelectorAll('.ws-seats .ws-seat:not(.named)')].map((r) => {
    const st = [...r.classList].find((c) => c.startsWith('st-')).slice(3); const d = dotOf(r.dataset.sid);
    return d === null || d === st ? null : `${r.dataset.sid}:${d}≠${st}`; }).filter(Boolean);
  const rates = [...document.querySelectorAll('#ws-usage .wsu-rate')].length;
  return { rows, heads, docOver: document.documentElement.scrollWidth > innerWidth,
    tabsOver: tabs ? tabs.scrollWidth > tabs.clientWidth + 1 : null,
    oldCtx: [...document.querySelectorAll('.wsu-head')].some((h) => h.textContent === '페인 CTX'),
    panes: document.querySelectorAll('#root .pane').length, nameShort, mismatch, rates,
    gutter: tabs ? getComputedStyle(tabs).scrollbarGutter : null };  // (master#46a7c27d) 스크롤바 자리 — 간결 = stable · 끔 = auto
}
"""

failures: list[str] = []


def check(cond: bool, msg: str) -> None:
    print(f"  [{'PASS' if cond else 'FAIL'}] {msg}")
    if not cond:
        failures.append(msg)


def serve(root: Path):
    handler_cls = type("Quiet", (http.server.SimpleHTTPRequestHandler,), {"log_message": lambda *a: None})
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), lambda *a, **kw: handler_cls(*a, directory=str(root), **kw))
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    return httpd, httpd.server_address[1]


def main() -> int:
    from playwright.sync_api import sync_playwright

    if not (DIST / "index.html").exists():
        print("ui/dist 없음 — sh ui/build.sh 먼저")
        return 2
    OUT.mkdir(parents=True, exist_ok=True)
    httpd, port = serve(DIST)
    try:
        with sync_playwright() as p:
            # 설치된 playwright 판과 브라우저 판이 어긋난 기계: CHROME_PATH 로 이미 있는 실행 파일을 쓴다(새로 내려받지 않는다)
            exe = os.environ.get("CHROME_PATH")
            browser = p.chromium.launch(executable_path=exe) if exe else p.chromium.launch()
            for name, seats in SCENARIOS.items():
                js_seats = [dict(sid=s[0], no=s[1], role=s[2], cwd=s[3], act=s[4], raw=s[5], approval=s[6], self=s[7], task=s[8], ctx=s[9]) for s in seats]
                for w, h, calm in ((1920, 1200, "0"), (1280, 800, "0"), (1920, 1200, "1"), (1280, 800, "1")):
                    print(f"== {name} @ {w}x{h} · 간결 {calm}")
                    ctx = browser.new_context(viewport={"width": w, "height": h})
                    pg = ctx.new_page()
                    errs: list[str] = []
                    pg.on("pageerror", lambda e: errs.append(str(e)[:200]))
                    pg.on("console", lambda m: errs.append(m.text[:200]) if m.type == "error" else None)
                    pg.add_init_script(f"localStorage.setItem('cys-sidebar-calm', '{calm}');")  # (A+) 깃발 끔·켬 — 끔 = 1.1.21 화면 그대로
                    pg.add_init_script(SHIM.replace("__SEATS__", json.dumps(js_seats)))
                    pg.goto(f"http://127.0.0.1:{port}/index.html")
                    # 3초 고리 + 10초 사이드바 고리(승인 좌석) 한 바퀴를 기다린다
                    pg.wait_for_timeout(11500)
                    st = pg.evaluate(JS_STATE)
                    shot = OUT / f"{name}-{w}{'-calm' if calm == '1' else ''}.png"
                    pg.screenshot(path=str(shot))
                    print(f"  캡처 {shot}")
                    check(len(st["rows"]) == len(seats), f"좌석 줄 수 {len(st['rows'])} = 좌석 수 {len(seats)}")
                    check(not st["oldCtx"], "옛 「페인 CTX」 머리 없음")
                    check(not st["docOver"], "문서 가로 넘침 0")
                    check(st["tabsOver"] is False, "사이드바 목록 가로 넘침 0")
                    check(not any(r["over"] for r in st["rows"]), "좌석 줄 한 줄 안에서 넘침 0")
                    # (master#46a7c27d) 스크롤바 자리 고정 = 간결 + 막대 300px 이상만 — 기본 폭 216px 은 auto(이름 6글자 폭 지키기)
                    check(st["gutter"] == "auto", f"스크롤바 자리 = 기본 폭 216px 에서 auto(간결 {calm}) → {st['gutter']}")
                    if calm == "1" and name == "workers7" and w == 1920:
                        pg.evaluate("() => localStorage.setItem('cys-wsbar-w', '487')")
                        pg.reload()
                        pg.wait_for_timeout(4500)
                        g2 = pg.evaluate("() => getComputedStyle(document.getElementById('ws-tabs')).scrollbarGutter")
                        check(g2 == "stable", f"스크롤바 자리 = 간결 + 막대 487px 에서 stable → {g2}")
                        pg.evaluate("() => localStorage.removeItem('cys-wsbar-w')")
                        pg.reload()
                        pg.wait_for_timeout(4500)
                    if calm == "0":
                        groups = {s[3].replace("\\", "/").rstrip("/").split("/")[-1] for s in seats if s[2] not in ("master", "cso")}
                        if len(groups) <= 1:
                            check(st["heads"] == [], f"묶음 {len(groups)}개 = 머리 없음(왕초보 화면)")
                        else:
                            check(st["heads"] == ["site", "lms", "video"], f"묶음 머리 = 처음 나타난 순 {st['heads']}")
                        if name == "workers7":
                            got = {r["no"]: (r["shape"], r["tag"]) for r in st["rows"]}
                            check(got == EXPECT7, f"상태 모양·꼬리표 판정표 일치 {got}")
                            # (조각2a) 노브 기본 켜짐 + 묶음 3개 = 첫 묶음(site 3)만 + 고정 2 = 5칸 · 나머지는 떼어 둠(살아 있음)
                            check(st["panes"] == 5, f"묶음 탭: 보이는 칸 = 고정 2 + site 3 = 5 ({st['panes']})")
                            # (2b · master#357e735a) 탭 머리 줄 = 고정 기둥 오른쪽 영역 위에만 · 탭 3개 · 탭 누름 = 그 묶음 + 고정 좌석 그대로
                            tb = pg.evaluate("""() => { const b = document.querySelector('#root .group-tabbar'); const m = document.querySelector('#root .pane[data-sid="1"]');
                              if (!b || !m) return null; return { left: Math.round(b.getBoundingClientRect().left), mRight: Math.round(m.getBoundingClientRect().right),
                              tabs: [...b.querySelectorAll('.group-tab-name')].map((x) => x.textContent), active: b.querySelector('.group-tab.active .group-tab-name')?.textContent,
                              over: b.scrollWidth > b.clientWidth + 1, cut: [...b.querySelectorAll('.group-tab-name')].some((x) => x.scrollWidth > x.clientWidth + 1) }; }""")
                            check(tb is not None and not tb["over"] and not tb["cut"], f"탭 줄 넘침·이름 잘림 0 @ {w} {tb and (tb['over'], tb['cut'])}")
                            check(tb is not None and tb["left"] >= tb["mRight"] and tb["tabs"] == ["site", "lms", "video"] and tb["active"] == "site", f"탭 줄 = 고정 기둥 오른쪽 위 {tb}")
                            if w == 1920:
                                pg.screenshot(path=str(OUT / f"{name}-{w}-tabs.png"))
                                pg.click('#root .group-tab:nth-child(3)')
                                pg.wait_for_timeout(300)
                                vis = pg.evaluate("() => [...document.querySelectorAll('#root .pane')].map((p) => +p.dataset.sid).sort((a,b)=>a-b)")
                                check(vis == [1, 2, 8, 9], f"video 탭 = 고정 1·2 + video 8·9 {vis}")
                                pg.screenshot(path=str(OUT / f"{name}-{w}-tab-video.png"))
                                # (codex 1R 경미) 탭 화면에서 고정 기둥 경계 끌기 — 끄는 중 경계가 손을 따라가고(래퍼 flex 갱신) · 탭을 바꿔도 같은 자리
                                DIV = "() => { const d = document.querySelector('#root > .split.row > .divider'); if (!d) return null; const r = d.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; }"
                                d0 = pg.evaluate(DIV)
                                check(d0 is not None, "고정 기둥 경계 있음")
                                if d0:
                                    tx = d0["x"] + 160
                                    pg.mouse.move(d0["x"], d0["y"])
                                    pg.mouse.down()
                                    pg.mouse.move(tx, d0["y"], steps=6)
                                    mid = pg.evaluate(DIV)
                                    pg.mouse.up()
                                    pg.wait_for_timeout(200)
                                    d1 = pg.evaluate(DIV)
                                    check(mid is not None and abs(mid["x"] - tx) <= 3, f"끄는 중 경계 = 손 위치 ±3px ({mid and round(mid['x'])} vs {round(tx)})")
                                    pg.click('#root .group-tab:nth-child(1)')
                                    pg.wait_for_timeout(300)
                                    d2 = pg.evaluate(DIV)
                                    check(d1 is not None and d2 is not None and abs(d1["x"] - d2["x"]) <= 2, f"끈 뒤 = 탭 바꾼 뒤 경계 같은 자리 ±2px ({d1 and round(d1['x'])} → {d2 and round(d2['x'])})")
                                    pg.click('#root .group-tab:nth-child(3)')
                                    pg.wait_for_timeout(300)
                            if w == 1920:
                                pg.click('.ws-seat[data-sid="6"]')  # 934 = lms 묶음 → 그 좌석만 넓게
                                pg.wait_for_timeout(300)
                                vis = pg.evaluate("() => [...document.querySelectorAll('#root .pane')].map((p) => +p.dataset.sid).sort((a,b)=>a-b)")
                                check(vis == [1, 2, 6], f"좌석 줄 클릭 = 그 좌석만 넓게 + 고정 좌석 {vis}")
                                pg.screenshot(path=str(OUT / f"{name}-{w}-zoom.png"))
                                pg.click('.ws-seat[data-sid="6"]')  # 다시 누르면 풀림 → lms 묶음 전체
                                pg.wait_for_timeout(300)
                                vis = pg.evaluate("() => [...document.querySelectorAll('#root .pane')].map((p) => +p.dataset.sid).sort((a,b)=>a-b)")
                                check(vis == [1, 2, 6, 7], f"같은 줄 다시 누름 = 넓게 보기 풀림 → 그 묶음(lms) 전체 {vis}")
                                pg.evaluate("() => localStorage.setItem('cys-group-tabs', '0')")
                                pg.reload()
                                pg.wait_for_timeout(4500)
                                n = pg.evaluate("() => document.querySelectorAll('#root .pane').length")
                                check(n == 9, f"노브 끔 = 지금처럼 전부 나란히 9칸 ({n})")
                                pg.evaluate("() => localStorage.removeItem('cys-group-tabs')")
                    else:
                        # (A+) 깃발 켬 — 간결 화면 단언
                        exp_heads = ["멈춤", "site", "video"] if name == "workers7" else []
                        check(st["heads"] == exp_heads, f"(간결) 묶음 머리 = 멈춤 + 2좌석 이상 묶음만 {st['heads']}")
                        check(all(r["tag"] is None for r in st["rows"]), "(간결) 꼬리표 0(승인 = 알약 · 확인 = 굵은 이름)")
                        check(all(r["oneLine"] for r in st["rows"]), f"(간결) 좌석 = 언제나 한 줄 {[r['no'] for r in st['rows'] if not r['oneLine']]}")
                        if name == "workers7":
                            got = {r["no"]: (r["shape"], r["pill"], r["unread"], r["ctx"]) for r in st["rows"]}
                            check(got == EXPECT7_CALM, f"(간결) 모양·알약·굵은 이름·CTX 판정표 일치 {got}")
                            check([r["no"] for r in st["rows"]] == ORDER7_CALM, f"(간결) 줄 순서 = 고정 → 멈춤 → 묶음 {[r['no'] for r in st['rows']]}")
                            grp = {r["no"]: r["group"] for r in st["rows"] if r["group"] is not None}
                            check(grp == GROUP7_CALM, f"(간결) 줄마다 묶음 이름(data-group) = 폴더 {grp}")
                            if w == 1920:
                                pg.click('.ws-seat[data-sid="6"]')  # 934(멈춤 칸) → 그 좌석만 넓게 — 종전과 같은 동작
                                pg.wait_for_timeout(300)
                                vis = pg.evaluate("() => [...document.querySelectorAll('#root .pane')].map((p) => +p.dataset.sid).sort((a,b)=>a-b)")
                                check(vis == [1, 2, 6], f"(간결) 멈춤 칸 줄 클릭 = 그 좌석만 넓게 + 고정 좌석 {vis}")
                                pg.click('.ws-seat[data-sid="6"]')
                                pg.wait_for_timeout(300)
                    check(not st["nameShort"], f"이름이 잘리면 최소 6글자 폭 {st['nameShort']}")
                    check(not st["mismatch"], f"역할 점 = 좌석 줄(같은 좌석 같은 값) {st['mismatch']}")
                    check(st["rates"] >= 1, f"사용량 칸 막대 그려짐 {st['rates']}")
                    check(not errs, f"콘솔 오류 0 {errs[:3]}")
                    ctx.close()
            # (codex 1R ③ · master#40414e92) 가용 폭 단계 — 「승인 대기 + CTX 85% + 긴 이름」 · 「CTX 85% + 긴 이름」 · 216px·100% / 176px·140%
            tight = [dict(sid=1, no=900, role="master", cwd="/Users/x/axdev", act="working", raw="active", approval=False, self=None, task=None, ctx=41),
                     dict(sid=2, no=935, role="worker-5", cwd="/Users/x/axdev/lms", act="waiting_for_input", raw="permission", approval=True, self=None, task="긴 이름 좌석 — 6강 영상 자막 교정과 발행 준비", ctx=85),
                     dict(sid=3, no=936, role="worker-6", cwd="/Users/x/axdev/site", act="working", raw="active", approval=False, self="working", task="홈 화면 모바일 메뉴 접힘 실측과 교정", ctx=85),
                     dict(sid=4, no=901, role="cso", cwd="/Users/x/axdev/cso", act="waiting_for_input", raw="permission", approval=True, self=None, task=None, ctx=85)]  # (codex r2 ③) 승인 대기 고정 좌석 + CTX 85%
            TJS = """() => [...document.querySelectorAll('.ws-seats.calm .ws-seat:not(.fixed)')].map((r) => { const n = r.querySelector('.ws-seat-name'); const em = parseFloat(getComputedStyle(n).fontSize);
              const p = r.querySelector('.ws-seat-pill'); const c = r.querySelector('.ws-seat-ctx');
              return { no: r.querySelector('.ws-seat-no').textContent, nameEm: Math.round(n.clientWidth / em * 100) / 100, over: r.scrollWidth > r.clientWidth + 1,
                pill: p ? (p.getBoundingClientRect().width > 12 ? 'text' : 'dot') : null, ctx: c && c.offsetParent !== null ? c.textContent : null }; })"""
            FJS = """() => [...document.querySelectorAll('.ws-seats.calm .ws-seat.fixed')].map((r) => { const c = r.querySelector('.ws-seat-ctx'); return { no: r.querySelector('.ws-seat-no').textContent, pill: !!r.querySelector('.ws-seat-pill'), ctx: c && c.offsetParent !== null ? c.textContent : null }; })"""
            for tw, tf in ((216, "1"), (216, "1.1"), (216, "1.4"), (176, "1"), (176, "1.1"), (176, "1.4"), (300, "1"), (300, "1.1"), (300, "1.4")):
                print(f"== (간결 · 가용 폭 단계) {tw}px · {tf}배")
                ctx = browser.new_context(viewport={"width": 1920, "height": 1200})
                pg = ctx.new_page()
                errs = []
                pg.on("pageerror", lambda e: errs.append(str(e)[:200]))
                pg.add_init_script(f"localStorage.setItem('cys-sidebar-calm', '1'); localStorage.setItem('cys-wsbar-w', '{tw}'); localStorage.setItem('cys-wsbar-font', '{tf}');")
                pg.add_init_script(SHIM.replace("__SEATS__", json.dumps(tight)))
                pg.goto(f"http://127.0.0.1:{port}/index.html")
                pg.wait_for_timeout(11500)
                rows = {r["no"]: r for r in pg.evaluate(TJS)}
                pg.locator('#wsbar').screenshot(path=str(OUT / f"tight-{tw}-{tf}.png"))
                check(set(rows) == {"935", "936"} and not any(r["over"] for r in rows.values()), f"(간결·가용 폭) 줄 넘침 0 @ {tw}px·{tf}배 {rows}")
                # 보이는 부가 정보(알약 글 · CTX)가 있는 줄은 이름 ≥ 6em · 다 접힌 줄은 이름 0 아님(≥ 2em)
                check(all(r["nameEm"] >= (5.95 if (r["pill"] == "text" or r["ctx"]) else 2) for r in rows.values()), f"(간결·가용 폭) 이름 폭 = 부가 정보가 보이면 ≥ 6em · 아니면 ≥ 2em @ {tw}px·{tf}배 {[(k, r['nameEm'], r['pill'], r['ctx']) for k, r in rows.items()]}")
                fx = {r["no"]: r for r in pg.evaluate(FJS)}
                check(fx.get("901", {}).get("pill") and fx.get("901", {}).get("ctx") == "85%", f"(간결·가용 폭) 승인 대기 고정 좌석(cso 901) = 알약 + CTX 85% 늘 보임 @ {tw}px·{tf}배 {fx}")
                if (tw, tf) == (216, "1"):
                    check(all(r["nameEm"] >= 5.95 for r in rows.values()), f"(간결·216px·100%) 이름 ≥ 6글자 폭 {[(k, r['nameEm']) for k, r in rows.items()]}")
                    check(rows.get("935", {}).get("pill") == "text" and rows.get("935", {}).get("ctx") is None, f"(간결·216px·100%) 승인 줄 = 알약 글 · CTX 85% 는 말풍선으로 {rows.get('935')}")
                    check(rows.get("936", {}).get("ctx") == "85%", f"(간결·216px·100%) 알약 없는 줄 = CTX 85% 보임 {rows.get('936')}")
                elif (tw, tf) == (176, "1.4"):
                    check(rows.get("935", {}).get("pill") == "dot" and all(r["ctx"] is None for r in rows.values()), f"(간결·176px·140%) 알약 = 점 · CTX 말풍선으로 {rows}")
                check(not errs, f"(간결·가용 폭) 콘솔 오류 0 {errs[:3]}")
                ctx.close()
            browser.close()
    finally:
        httpd.shutdown()
    print("\nRESULT:", "PASS" if not failures else f"FAIL ({len(failures)})")
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main())
