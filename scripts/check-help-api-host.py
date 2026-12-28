#!/usr/bin/env python3
"""check-help-api-host.py — 앱이 부르는 도움 서버 주소가 정말 우리 서버로 답하는가(발행 전 · 읽기 한 번).

왜: 주소를 옮긴 판(1.1.25)이 서버 길보다 먼저 나가면 피드백과 하루 보고가 모두 끊긴다. 새 주소에는 사이트가 이미 있어
    404 만으로는 못 가른다 — 사이트의 「없는 페이지」 는 HTML, 우리 서버는 JSON(`"error":"not_found"`)이다.
주소는 앱 소스(`src-tauri/src/feedback.rs` FEEDBACK_BASE_DEFAULT)에서 읽는다 — 손으로 옮겨 적지 않는다.
쓰는 법: python3 scripts/check-help-api-host.py [--base <주소>]
끝 코드: 0 = 우리 서버 · 1 = 우리 서버가 아님(발행 금지) · 2 = 못 쟀음(네트워크·소스 · 통과 아님)
"""
import json
import pathlib
import re
import sys
import urllib.error
import urllib.request

PROBE = "/api/help/nonexistent-probe"   # 없는 번호 읽기 — 서버에 아무것도 남기지 않는다


def base_from_source():
    src = pathlib.Path(__file__).resolve().parent.parent / "src-tauri" / "src" / "feedback.rs"
    m = re.search(r'FEEDBACK_BASE_DEFAULT: &str = "([^"]+)"', src.read_text(encoding="utf-8"))
    return m.group(1) if m else None


def is_our_server(status, content_type, body):
    """우리 서버의 「없는 번호」 답인가(순수) — 404 ∧ JSON ∧ error=not_found."""
    if status != 404 or "json" not in (content_type or "").lower():
        return False
    try:
        d = json.loads(body)
    except ValueError:
        return False
    return isinstance(d, dict) and d.get("error") == "not_found"


def fetch(url):
    req = urllib.request.Request(url, headers={"User-Agent": "cysr-release-check"})
    try:
        with urllib.request.urlopen(req, timeout=15) as r:
            return r.status, r.headers.get("Content-Type"), r.read(65536)
    except urllib.error.HTTPError as e:
        return e.code, e.headers.get("Content-Type"), e.read(65536)


def main(argv):
    if argv and (len(argv) != 2 or argv[0] != "--base"):
        print(__doc__, file=sys.stderr)
        return 2
    try:
        base = argv[1] if argv else base_from_source()
        if not base:
            print("못 쟀음: 앱 소스에서 주소를 찾지 못했다", file=sys.stderr)
            return 2
        url = base.rstrip("/") + PROBE
        status, ctype, body = fetch(url)
    except (OSError, ValueError) as e:
        print(f"못 쟀음: {type(e).__name__}", file=sys.stderr)
        return 2
    ok = is_our_server(status, ctype, body)
    print(f"{'통과' if ok else '붉음'} · {url} → {status} {ctype}" + ("" if ok else " · 우리 서버가 아니다. 서버 길을 먼저 연다(발행 금지)"))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
