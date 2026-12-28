#!/usr/bin/env python3
"""`captcha` 글자와 진짜 captcha 쪽을 가르는 시험 (1.1.25 · TICKET=cysr-1125-small3-1223).

증상: 위키백과는 모든 문서의 설정 스크립트에 `hcaptcha` 라는 글자를 싣는다. 200 으로 본문을 다 받고도
「막힘」 으로 판정했다(ko.wikipedia 「서울」 · 2.6MB). 2026-12-23 실물에서 잰 「링크·메뉴를 뺀 읽는 글」:
  정상  = 서울 102,086자 · 영주시 12,679자 · 영문 CAPTCHA 문서 24,253자
  진짜 captcha 쪽 = reCAPTCHA 시연 0자 · hCaptcha 시연 187자
망에 접속하지 않는다. 실행: python3 engine/tests/test_captcha_word.py
"""
from __future__ import annotations

import os
import sys
import time

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
sys.path.insert(0, ROOT)

from engine.validators import Verdict, validate  # noqa: E402


class _Resp:
    def __init__(self, text, status=200, cookies=None):
        self.status_code = status
        self.text = text
        self.headers = {"Content-Type": "text/html"}
        self.cookies = cookies or {}


ARTICLE = "<p>서울은 한강을 끼고 있는 도시이며 오래된 궁과 새 건물이 함께 있다.</p>\n" * 200
CONFIG = '<script>RLCONF={"wgConfirmEditCaptchaNeededForGenericEdit":"hcaptcha"};</script>'
MENU = '<nav><ul>' + '<li><a href="/c">아주 긴 분류 이름이 들어 있는 메뉴 한 줄</a></li>' * 400 + '</ul></nav>'
WIDGET = '<div class="g-recaptcha" data-sitekey="k"></div><p>계속하려면 로봇이 아님을 확인해 주세요.</p>'


def page(body, head=""):
    return f"<!DOCTYPE html><html><head><title>t</title>{head}</head><body>{body}</body></html>"


def verdict(text, status=200, **kw):
    cookies = kw.pop("cookies", None)
    return validate(_Resp(text, status, cookies), **kw)


OK_CASES = {
    "설정 스크립트에만 있는 글자(위키백과 꼴)": page(ARTICLE, CONFIG),
    "captcha 를 다루는 긴 기사": page("<h1>CAPTCHA</h1>" + ARTICLE + "<p>captcha 의 역사</p>"),
    "긴 글 아래 댓글 칸의 확인 상자": page(ARTICLE + '<form>' + WIDGET + '</form>'),
    "PIPINI-1223 재현": "<html><title>t</title><body>" + "<p>ordinary article text about a city</p>" * 3000 + "captcha</body></html>",
}
BLOCKED_CASES = {
    "확인 상자만 있는 쪽": page(WIDGET),
    "스크립트가 아주 큰 확인 쪽": page(WIDGET + "<script>" + "var a='some long text here';" * 9000 + "</script>"),
    "메뉴가 긴 사이트 틀 안의 확인 쪽": page(MENU + WIDGET + "<footer>" + ARTICLE + "</footer>"),
    "주석에 긴 글을 숨긴 확인 쪽": page("<!-- " + ARTICLE.replace("<p>", "").replace("</p>", "") + " -->" + WIDGET),
    "noscript 에 긴 글을 숨긴 확인 쪽": page("<noscript>" + ARTICLE + "</noscript>" + WIDGET),
    "닫히지 않은 스크립트 뒤에 긴 글": page(WIDGET + "<script>" + ARTICLE),
    "끝까지 못 받은 쪽": "<html><body>" + ARTICLE + "captcha",
    "짧은 글과 확인 상자": page("<p>접속이 많아 잠시 확인합니다.</p>" * 20 + WIDGET),
}


def t_article_with_the_word_is_not_blocked():
    bad = {n: verdict(t).to_dict() for n, t in OK_CASES.items() if verdict(t).verdict != Verdict.WEAK_OK}
    assert not bad, bad


def t_real_captcha_page_stays_blocked():
    bad = {n: verdict(t).to_dict() for n, t in BLOCKED_CASES.items() if verdict(t).verdict != Verdict.CHALLENGE}
    assert not bad, bad


def t_refused_status_stays_blocked():
    for status in (403, 406, 202, 302):
        v = verdict(page(ARTICLE, CONFIG), status)
        assert v.verdict == Verdict.CHALLENGE, (status, v.to_dict())


def t_other_block_words_still_decide():
    for word in ("Access Denied", "Checking your browser", "DataDome", "사용자 활동 검토 요청 및 안내"):
        v = verdict(page(ARTICLE + f"<p>{word}</p>", CONFIG))
        assert v.verdict == Verdict.CHALLENGE, (word, v.to_dict())


def t_unresolved_sensor_is_still_not_success():
    v = verdict(page(ARTICLE, CONFIG), cookies={"_abck": "x~-1~y"})
    assert v.verdict == Verdict.SUSPECT_OK, v.to_dict()


def t_says_why():
    v = verdict(page(ARTICLE, CONFIG))
    assert any("captcha" in r for r in v.reasons), v.reasons


def t_broken_markup_is_fast():
    for junk in ("<" * 400_000, "<a " * 150_000, "<!-- " * 100_000, "<script>" * 60_000, "<nav><a>" * 60_000):
        t0 = time.time()
        verdict(page(junk + "captcha"))
        assert time.time() - t0 < 5, (junk[:8], time.time() - t0)


if __name__ == "__main__":
    failed = 0
    for name, fn in sorted((n, f) for n, f in globals().items() if n.startswith("t_")):
        try:
            fn()
            print(f"  ✓ {name}")
        except AssertionError as e:
            failed += 1
            print(f"  ✗ {name}: {str(e)[:600]}")
    print("FAIL" if failed else "PASS", failed)
    sys.exit(1 if failed else 0)
