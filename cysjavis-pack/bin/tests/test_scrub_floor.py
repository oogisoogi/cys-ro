#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_scrub_floor.py — 1.1.24 javis_scrub floor 층 회귀 잠금(보안 · 설계 DESIGN-FLOOR §5 T1~T10 + 검증 반례 E1~E12).

잣대(기준판 = 같은 파일의 `_v1_scrub` · 1.1.23 엔진 그대로):
  T1  기준판이 지운 비밀이 floor 출력에 남는 글 0(씨앗 고정 생성 · 기준판을 정답으로 둔 차이 시험)
  T2  floor(floor(x)) == floor(x)  — 기준판 스스로 멱등인 글에서
  T3  기준판이 floor 출력을 다시 읽어도 건수 0 · JSON 글은 floor 뒤에도 풀림
  T4/T5  더하기 양성·음성 · T6 원문 글자 보존 · T7 JSON 속 개인 키 · T8 폴백 사본 == 본체 · T9 깃발 · T10 시간
  E1~E12 독립 검증(cysr-1124-n1-floor-verify-1217)이 실행으로 깨 보인 반례 전부
  ③ 웨이크업 대기 파일 · ⑧ 표시 전용 칸
모든 비밀 꼴 값은 이 파일이 지어낸 가짜이고, 비밀 모양 글자는 실행 중에 이어 붙인다(팩 비밀 검사 오탐 방지).
표준 라이브러리만 · 부작용 = 임시 폴더뿐 · 직접 실행 시 전건 통과면 exit 0.
"""
import json
import os
import random
import re
import subprocess
import sys
import tempfile
import time
import unittest

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, BIN)
os.environ.pop("CYS_SCRUB_ENGINE", None)          # 이 과정 안의 import 는 늘 floor(깃발 시험은 자식 과정으로)
import javis_scrub as S  # noqa: E402

MASK = S.MASK.strip()
AK, GH, SK, XO = "AK" + "IA", "gh" + "p_", "s" + "k-", "xo" + "xb-"
PEM_B, PEM_E = "-----BEGIN " + "PRIVATE KEY-----", "-----END " + "PRIVATE KEY-----"
BEARER = "Bear" + "er "
V1 = S._v1_scrub
N = S._normalize


def jwt(r):
    a = lambda k: "".join(r.choice("ABCDEFGHJKMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz23456789_-") for _ in range(k))
    return "eyJ" + a(12) + ".eyJ" + a(14) + "." + a(16)


# ───── 씨앗 고정 생성기(T1~T3) — 심은 비밀값을 함께 돌려준다 ─────
_AN = "ABCDEFGHJKMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz23456789"
NOISE = ["작업 완료", "로그", "①", "＂인용＂", "café", "e\u0301", "\u200b", "\u2066x\u2069", "👍🏽", "㈜", "ﬁle",
         "a_token_b", "token_usage", "secret_scan", "http://auth_token:50051/v1", "x=1", "/tmp/a.txt",
         "ops@example.com", "postgres://db:5432/app", "rc=0", "TOKEN_COUNT=5", "비밀번호_정책 변경", "＝", "：/／"]
SEPS = [" ", "", ",", "|", "\n", "&", ";", "=", ":", "\t", "\\n", "\""]


def _val(r, k=16):
    v = "".join(r.choice(_AN) for _ in range(k))
    return v[:-2] + r.choice("23456789") + r.choice("abcdefgh")


def _secret(r):
    v = _val(r)
    k = r.randrange(13)
    if k == 0: return "token=" + v, v
    if k == 1: return "password: " + v, v
    if k == 2: return "비밀번호=" + v, v
    if k == 3: return SK + v + v, v
    if k == 4: return GH + v + v, v
    if k == 5:
        u = "".join(r.choice("ABCDEFGHJKLMNPQRSTUVWXYZ234567") for _ in range(16)); return AK + u, u
    if k == 6: return XO + v, v
    if k == 7: return BEARER + v + v, v
    if k == 8: return PEM_B + "\n" + v + "\n" + PEM_E, v
    if k == 9:
        j = jwt(r); return j, j
    if k == 10: return "mysql://u" + v[:3] + ":" + v + "@db.example.com/x", v
    if k == 11: return "client_secret=" + v, v
    return "GITHUB_TOKEN=" + v, v


def sample(r):
    parts, planted = [], []
    for _ in range(r.randint(2, 7)):
        if r.random() < 0.45:
            s, v = _secret(r); parts.append(s); planted.append(v)
        else:
            parts.append(r.choice(NOISE))
        parts.append(r.choice(SEPS))
    t = "".join(parts)
    w = r.random()
    if w < 0.25:
        t = json.dumps({"m": t, "n": r.randint(0, 99999), "ok": True}, ensure_ascii=r.random() < 0.5)
    elif w < 0.4:
        t = json.dumps([t, 7, None], separators=(",", ":"))
    return t, planted


def base_idem(x):
    b = V1(x)[0]
    return V1(b)[1] == 0


class T1_T3_DiffAgainstBase(unittest.TestCase):
    N_CASES = 2000

    def test_T1_no_regression_vs_base(self):
        r = random.Random(20261217)
        bad = []
        for _ in range(self.N_CASES):
            x, planted = sample(r)
            b, nb = V1(x)
            if not nb:
                continue
            f = N(S.scrub(x)[0])
            for v in planted:
                if v not in N(b) and v in f:
                    bad.append((x, v))
        self.assertEqual(bad[:3], [], "기준판이 지운 비밀이 floor 에 남음 %d" % len(bad))

    def test_T2_idempotent(self):
        r = random.Random(4242)
        bad = []
        for _ in range(self.N_CASES):
            x, _ = sample(r)
            if not base_idem(x):
                continue
            f = S.scrub(x)[0]
            if S.scrub(f)[0] != f:
                bad.append(x)
        self.assertEqual(bad[:3], [])

    def test_T3_mixed_reread(self):
        r = random.Random(777)
        bad = []
        for _ in range(self.N_CASES):
            x, _ = sample(r)
            f, nf = S.scrub(x)
            if base_idem(x) and V1(f)[1]:
                bad.append(("옛 엔진 다시 셈", x))
            try:
                json.loads(x)
            except ValueError:
                continue
            if nf:
                try:
                    json.loads(f)
                except ValueError:
                    bad.append(("JSON 깨짐", x))
        self.assertEqual(bad[:3], [])


class T4_T8_Fixed(unittest.TestCase):
    def assertMasked(self, x, gone, keep=""):
        out, n = S.scrub(x)
        self.assertGreater(n, 0, x)
        self.assertNotIn(gone, out, x)
        if keep:
            self.assertIn(keep, out, x)

    def assertSame(self, x):
        self.assertEqual(S.scrub(x), (x, 0), x)

    def test_T4_additions_positive(self):
        r = random.Random(1)
        j = jwt(r)
        self.assertMasked("응답 " + j + " 끝", j, "응답 ")
        self.assertMasked("mysql://root:Zq7pw9Xk@db:3306/app", "Zq7pw9Xk", "mysql://root:")
        self.assertMasked("redis://:Zq7pw9Xk@cache:6379", "Zq7pw9Xk", "@cache:6379")
        self.assertMasked("smb://svc:Zq7pw9Xk@nas/share", "Zq7pw9Xk", "@nas/share")
        self.assertMasked("ssh://ops:Zq7pw9Xk@bastion:22", "Zq7pw9Xk", "@bastion:22")
        self.assertMasked("client_secret=Ab3Kq9Zz1234abcd", "Ab3Kq9Zz1234abcd")
        self.assertMasked("GITHUB_TOKEN=Ab3Kq9Zz1234abcdEF56;echo ok", "Ab3Kq9Zz1234abcdEF56", ";echo ok")
        self.assertMasked("AWS_SECRET_ACCESS_KEY=Ab3Kq9Zz1234abcdEF56", "Ab3Kq9Zz1234abcdEF56")
        self.assertMasked("x.auth_token=Zq7pw9XkAb3Kq9Zz", "Zq7pw9XkAb3Kq9Zz")
        self.assertMasked("client_secret=Ab3Kq9Zz1234abcd,next=1", "Ab3Kq9Zz1234abcd", ",next=1")
        self.assertMasked("client_secret=" + '"' + "Ab3Kq9Zz1234abcd" + '"' + " rest", "Ab3Kq9Zz1234abcd", " rest")
        o = S.scrub_obj({"api_keys": ["opaqueA1", "opaqueB2"], "secret": {"v": "opaqueC3"}, "passwords": ["opaqueD4"]})
        self.assertNotIn("opaque", json.dumps(o))
        o = S.scrub_obj({"token": ["opaqueE5"], "비밀번호": {"x": "opaqueF6"}})
        self.assertNotIn("opaque", json.dumps(o, ensure_ascii=False))

    def test_1129_mail_address_as_the_user(self):
        for x, keep in (("smtp://me@example.org:Zq7pw9Xk@smtp.example.org:587", "smtp://me@example.org:"),
                        ("보냄 smtps://no-reply@mail.example.co.kr:Zq7pw9Xk@relay:465 끝", "@relay:465 끝"),
                        ("mongodb+srv://me@example.org:Zq7pw9Xk@db.example.net/app", "@db.example.net/app")):
            self.assertMasked(x, "Zq7pw9Xk", keep)
        for x in ("ssh://ops@bastion.example.com:2222 admin@example.com", "ssh://ops@bastion.example.com:2222,admin@example.com",
                  "ssh://ops@bastion.example.com:2222으로접속후admin@example.com에게보고", "smtp://me@example.org:587",
                  "smtp://me@example.org:${PW}@relay", "smtp://me@example.org:<비밀번호>@relay"):
            self.assertSame(x)

    def test_1129_password_folded_over_a_line(self):
        for nl in ("\n", "\r\n", "\n    "):
            self.assertMasked("postgres://u:pas9Zq" + nl + "sword7Xk@host/db 끝", "sword7Xk", "@host/db 끝")
            self.assertNotIn("pas9Zq", S.scrub("postgres://u:pas9Zq" + nl + "sword7Xk@host/db")[0])
        self.assertMasked("smtp://me@example.org:pas9Zq\nsword7Xk@relay", "sword7Xk", "@relay")
        for x in ("redis://cache:6379\nadmin@example.com", "redis://cache:6379\r\n  admin@example.com",
                  "ssh://bastion:22\nssh://ops@bastion2:22", "redis://h:${PORT}\nops@example.com", "redis://h:<포트>\nops@example.com",
                  "ssh://bastion:\nadmin@example.com", "postgres://u:name\n\nops@example.com", "postgres://u:name\nto ops@example.com"):
            self.assertSame(x)

    def test_1129_secrets_in_dict_keys(self):
        j = jwt(random.Random(2))
        o = S.scrub_obj({"postgres://a:Zq7pw9Xk@db": "x", j: 1, "정상": {"client_secret=Ab3Kq9Zz1234abcd": [1]}, 7: "y"})
        flat = json.dumps(o, ensure_ascii=False)
        for gone in ("Zq7pw9Xk", j, "Ab3Kq9Zz1234abcd"):
            self.assertNotIn(gone, flat)
        self.assertEqual((o[7], len(o), list(o)[0][:13]), ("y", 4, "postgres://a:"))
        # 가려서 같은 이름이 되어도 값을 잃지 않는다
        o = S.scrub_obj({"redis://:Zq7pw9Xk@c": 1, "redis://:Ab3Kq9Zz@c": 2, "redis://:Qq8Ww7Ee@c": 3})
        self.assertEqual(list(o.values()), [1, 2, 3])
        # 민감 이름은 그대로 남고 값만 가린다
        self.assertEqual(S.scrub_obj({"api_token": "v", "n": 1}), {"api_token": MASK, "n": 1})

    def test_T5_additions_negative(self):
        for x in ("client_secret=${SECRET}", "GITHUB_TOKEN=<토큰>", "x_token=none", "client_secret=…",
                  "client_secret=Ab3Kq9Zz", "http://auth_token:50051/v1", "token_usage 12k", "secret_scan: pass",
                  "password_changed_at=2026-12-01", "DB_PASSWORD=비밀번호입니다설명문장abc123", "u:@@host",
                  "input_token=1500,output_token=320", "tls_secret=/etc/ssl/certs/server2026.pem"):
            self.assertSame(x)
        for o in ({"암호화": {"alg": "aes"}}, {"비밀번호_정책": {"min": "12"}}, {"password": 12345},
                  {"token_usage": {"model": "m-x", "by": ["lead"]}}, {"tokens": {"unit": "k"}},
                  {"stop_tokens": ["<|eot|>", "\n\n"]}):
            self.assertEqual(S.scrub_obj(o), S._v1_scrub_obj(o), o)

    def test_T6_raw_glyphs_kept(self):
        x = "① ＂인용＂ ㈜ café token=Ab3Kq9 끝"
        out, n = S.scrub(x)
        self.assertEqual(n, 1)
        self.assertTrue(out.startswith("① ＂인용＂ ㈜ café "), out)
        self.assertTrue(out.endswith(" 끝"), out)
        self.assertNotIn("Ab3Kq9", out)
        self.assertNotEqual(V1(x)[0][:2], "① ")            # 기준판은 ① 을 1 로 바꾼다(floor 만 원문 보존)

    def test_T7_private_key_in_json(self):
        body = "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo"
        for o in ({"k": PEM_B + "\n" + body + "\n" + PEM_E},
                  {"a": [1, PEM_B + "\n" + body], "b": "ok"},
                  [PEM_B + "\n" + body + "\n" + PEM_E, {"z": 3}],
                  {"lines": [PEM_B, body, PEM_E]},
                  {"m": "응답: " + PEM_B + "\\n" + body + "\\n" + PEM_E}):
            for sep in ((", ", ": "), (",", ":")):
                x = json.dumps(o, separators=sep)
                out, n = S.scrub(x)
                self.assertGreater(n, 0, x)
                self.assertNotIn(body, out, x)
                json.loads(out)

    def test_T8_fallback_copy_matches(self):
        with open(os.path.join(BIN, "javis_state_ledger.py"), encoding="utf-8") as fp:
            src = fp.read()
        blk = src[src.index("_FALLBACK_SECRETS = ["):]
        blk = blk[:blk.index("]\n") + 1]
        pats = re.findall(r're\.compile\(r"((?:[^"\\]|\\.)*)"\)', blk)
        self.assertEqual(pats, [p.pattern for p in S._SECRET_PATTERNS])


class T9_Flag(unittest.TestCase):
    def _engine(self, val):
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "CMUX_"))}
        if val is not None:
            env["CYS_SCRUB_ENGINE"] = val
        code = "import sys; sys.path.insert(0, %r); import javis_scrub as s; print(s._ENGINE_V1, s.scrub('① token=x')[0][:1])" % BIN
        r = subprocess.run([sys.executable, "-I", "-B", "-c", code], env=env, capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(r.stderr, "")                       # stderr 무출력(부모가 stderr 를 검사해도 깨지지 않게)
        return r.stdout.split()

    def test_flag_values(self):
        for v in ("v1", "V1", " v1 ", "v1\n"):
            self.assertEqual(self._engine(v), ["True", "1"], repr(v))      # 기준판 = ① 을 1 로 정규화
        for v in (None, "", "v2", "floor", "v1.1.23"):
            self.assertEqual(self._engine(v), ["False", "①"], repr(v))

    def test_base_suite_both_engines(self):
        env0 = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "CMUX_"))}
        for v in ("", "v1"):
            env = dict(env0, CYS_SCRUB_ENGINE=v)
            r = subprocess.run([sys.executable, "-B", os.path.join(BIN, "tests", "test_scrub.py")],
                               env=env, capture_output=True, text=True, timeout=300)
            self.assertEqual(r.returncode, 0, "test_scrub.py 깃발=%r\n%s" % (v, r.stdout[-800:]))

    def test_bare_random_refused(self):
        with self.assertRaises(ValueError):
            S.scrub("x", bare_random=True)
        with self.assertRaises(ValueError):
            S.scrub_obj({"a": "x"}, bare_random=True)


def best(f, x, k=3):
    t = 9e9
    for _ in range(k):
        t0 = time.perf_counter(); f(x); t = min(t, time.perf_counter() - t0)
    return t


class T10_Time(unittest.TestCase):
    SHAPES = {
        "password8080eyJ 반복": lambda n: ("password8080eyJ" + "a" * 9 + "." * 2) * n,
        "BEGIN 반복": lambda n: (PEM_B + "\n") * n,
        "민감 키 JSON": lambda n: json.dumps({"k%d_token" % i: "token=v%d" % i for i in range(n)}),
        "E2 결합 라벨 이어붙임": lambda n: ("a_token=" + "x" * 10 + "|") * n,
        "E2 질의 문자열": lambda n: "&".join("k%d_token=Ab3Kq9Zz1234abcd%d" % (i, i) for i in range(n)),
        "E10 JSON 배열 비밀": lambda n: json.dumps(["token=Ab3Kq9Zz%d" % i for i in range(n)]),
        "이름 머리만 이어짐": lambda n: "x" + "_token" * n,
        "접힌 주소 이어짐": lambda n: "redis://u:ab\ncd\nef " * n,
    }

    def test_linear(self):
        # 크기 두 배에 시간 세 배 안 = 네 배 크기에 아홉 배 안(제곱이면 16배). 두 점(64KiB · 256KiB)·최소 5회 —
        # 한 번 두 배만 재면 붐비는 기계에서 흔들림이 3배를 넘긴다(실측 2026-12-17 · 부하 10 · 선형인데 3.5배 1회).
        for name, g in self.SHAPES.items():
            n = 1
            while len(g(n)) < 64 * 1024:
                n *= 2
            x1, x4 = g(n), g(4 * n)
            t1, t4 = best(S.scrub, x1, 5), best(S.scrub, x4, 5)
            self.assertLess(t1, 1.0, "%s %dKB %.2f초" % (name, len(x1) // 1024, t1))
            self.assertLess(t4, 9 * max(t1, 0.005), "%s 네 배 %.3f → %.3f초" % (name, t1, t4))


class E_Counterexamples(unittest.TestCase):
    """BROKEN-EXAMPLES(E1~E12) — 값은 원 보고서 그대로(주소 꼴 메일만 example.com 으로)."""

    def test_E1_json_literals(self):
        for x, lit in (('{"a":"token=","p":98765432}', "98765432"), ('{"q":"비밀번호:","a":482913}', "482913"),
                       ('{"msg":"password:","code":482913,"ok":true}', "482913"),
                       ('{"msg":"password:","code":482913,"ok":true}', "true"),
                       ('{"a": "' + PEM_B + '", "b": 1234567890}', "1234567890"),
                       ('[{"k":"secret:"},null,7,{"z":"ok"}]', "7")):
            o, n = S.scrub(x)
            json.loads(o)
            self.assertGreater(n, 0, x)
            self.assertNotIn(lit, o.replace(S.MASK, ""), x)

    def test_E2_E10_no_quadratic(self):
        # 시간 잣대는 T10 한 곳(두 배에 세 배 안) — 여기서는 E2·E10 꼴이 거기 들었는지만 잠근다
        self.assertLessEqual({"E2 결합 라벨 이어붙임", "E2 질의 문자열", "E10 JSON 배열 비밀"}, set(T10_Time.SHAPES))

    def test_E3_idempotent(self):
        for x in (AK + "V1D4S8PGIXRSNY56amqp://7d:Q4rBzz@10.0.0.5:16870/x",
                  PEM_B + "\nQUJD\n" + PEM_E + "ftp://OY8fs:petnwAcx4ISRNrHK@db:3453/x",
                  "eyJ3ocfRivx3uLjyIX.eyJci3WsmvZ24ki.qtvEtFM4Rc-q589Z비밀번호 = 2Fs0g4JS22npvS",
                  AK + "4F09QFOU8N43UFHWｍysｑl：/／:Ｍ７hｕｏＺbwＫ@ｈ．exaｍｐｌe.ｃom:25２83/x",
                  "beare\u200cr  +aXStG+ERreGd+1R59yy6gvjhEO~cxEGQv-roKou=½\u200c" + XO + "agxOpKWn\u00adz-bTVqAmgUOBbKBTrMIFG "):
            o = S.scrub(x)[0]
            self.assertEqual(S.scrub(o)[0], o, x)
            self.assertEqual(V1(o)[1], 0, x)

    def test_E3_no_new_deletion_from_base_reread(self):
        # 기준판 스스로 멱등이 아닌 글(기준판 가림 뒤 token＝ 이 낱말 경계를 얻음)에서 floor 가 기준판보다 더 지우지 않는다
        x = "rc=0 " + AK + "YMUWRD6XATLW9SL2ｔｏｋｅｎ＝\t［2026-12-17T06:00:00+0900]|"
        self.assertIn("2026-12-17", S.scrub(x)[0])

    def test_E4_glued_tail_kept(self):
        for x, keep in (('응답: {"cmd":"export my_api_key=BwZQkW9KnYbsaRTfnH9hz1Ys","access_token":["a",45],"note":"hi"}',
                         '"access_token":["a",45],"note":"hi"}'),
                        ("client_secret=6bwz8nXTPvAXoxqnlNz|https://example.com/a@b:끝", "|https://example.com/a@b:끝")):
            o, n = S.scrub(x)
            self.assertGreater(n, 0)
            self.assertIn(keep, o)

    def test_E5_https_userinfo_not_added(self):
        for x in ("https://intra.example.com:8443으로접속후admin@example.com에게보고",
                  "http://localhost:8787에pastor@example.com이접속함",
                  "서버,http://10.0.0.5:8080,admin@example.com,비고없음", "|http://localhost:3000|ops@example.com|운영|",
                  "url=http://10.0.0.5:8080,담당=ops@example.com", "https://intra.example.com:8443\u200bops@example.com",
                  "http://localhost:8080@evil.example.com/", "http://[::1]:80@h/",
                  "https://deploy:ghx_abcdef1234@git.example.com/o/r.git"):
            self.assertEqual(S.scrub(x)[1], V1(x)[1], x)

    def test_E6_non_text_same_as_base(self):
        for x in (None, b"token=abc", 123, ["token=abc"]):
            with self.assertRaises(TypeError):
                S.scrub(x)
            with self.assertRaises(TypeError):
                V1(x)

    def test_E7_combo_value_boundaries(self):
        for x in ("input_token=1500,output_token=320", "max_token=4096&model=gpt4", "x_token=none,req_id=123456",
                  "tls_secret=/etc/ssl/certs/server2026.pem", 'access_token=os.environ["TOKEN_V2"]',
                  "client_secret=abcd1234...wxyz", "home_token=~/keys/deploy2026.key", "x_secret=(Ab3Kq9Zz1234abcd)",
                  "a_token=[Ab3Kq9Zz1234abcd]", "b_token='quoted';next"):
            self.assertEqual(S.scrub(x), (x, 0), x)

    def test_E8_plural_bundle_is_leafwise(self):
        for o in ({"stop_tokens": ["<|eot|>", "\n\n"]}, {"tokens": ["SELECT", "*", "FROM"]},
                  {"secrets": [{"name": "DEPLOY_KEY", "updated_at": "2026-12-01"}]}, {"secrets": {"count": "3"}}):
            self.assertEqual(S.scrub_obj(o), S._v1_scrub_obj(o), o)
        self.assertNotIn("opaque2", json.dumps(S.scrub_obj({"secrets": [{"github_token": "opaque2"}]})))

    def test_E9_conn_password_boundaries(self):
        for x in ("redis://localhost:6379,alice@example.com", "(ssh://bastion:2222)admin@example.com",
                  "postgres://user:<password>@localhost:5432/db", "mysql://root:${DB_PASS}@db/x",
                  "redis://h:6379;ops@example.com", "amqp://h:5672|ops@example.com"):
            self.assertEqual(S.scrub(x), (x, 0), x)

    def test_E11_deep_brackets_keep_additions(self):
        x = "[" * 100000 + '"client_secret=Ab3Kq9Zz1234abcd"' + "]" * 100000
        o, n = S.scrub(x)
        self.assertGreater(n, 0)
        self.assertNotIn("Ab3Kq9Zz1234abcd", o)

    def test_E12_count_is_merged_spans(self):
        for x in ("token=eyJabcdefgh1.eyJabcdefgh2.abcdefgh3", "password=mysql://u:pw12345@h/x"):
            self.assertEqual(S.scrub(x)[1], 1, x)


class CodexR1(unittest.TestCase):
    """codex 1R(2026-12-17) 반례 중 고친 것 — 최상위 JSON 글자열도 가린 뒤 JSON 으로 풀린다(기준판은 깨뜨림)."""

    def test_top_level_json_string(self):
        for x in ('"password=abc"', '"응답 token=Ab3Kq9 끝"', ' "secret: x" '):
            o, n = S.scrub(x)
            self.assertGreater(n, 0, x)
            self.assertIsInstance(json.loads(o), str)
        self.assertEqual(S.scrub('"plain"'), ('"plain"', 0))


class Callers(unittest.TestCase):
    """③ 웨이크업 대기 파일 · ⑧ 표시 전용 칸(state_ledger actor · hud fx 보관본)."""

    def test_wakeup_pending_masked_and_parked(self):
        root = tempfile.mkdtemp(prefix="scrubfloor-wk-")
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "CMUX_"))}
        env.update(JAVIS_ROOT=root, CYS_PACK_DIR=tempfile.mkdtemp(prefix="scrubfloor-pk-"))
        wk = os.path.join(BIN, "javis_wakeup.py")
        sec = "Ab3Kq9Zz1234abcd"
        for reason, payload in (("password=" + sec + " 확인", {"note": "client_secret=" + sec}),
                                ("다시", {"api_token": sec, "n": "2"})):         # 둘째 = 같은 (대상, 작업) 병합
            r = subprocess.run([sys.executable, "-B", wk, "enqueue", "--to", "master", "--task", "t1", "--reason", reason,
                                "--payload", json.dumps(payload), "--idempotency-key", "k-" + reason[:2]],
                               env=env, capture_output=True, text=True, timeout=60)
            self.assertEqual(r.returncode, 0, r.stderr)
        pend = os.path.join(root, "_round", "wakeups", "pending")
        files = os.listdir(pend)
        self.assertEqual(len(files), 1)
        with open(os.path.join(pend, files[0]), encoding="utf-8") as fp:
            raw = fp.read()
        self.assertNotIn(sec, raw)
        rec = json.loads(raw)
        self.assertEqual((rec["target"], rec["task_key"]), ("master", "t1"))          # 맞춰 보는 값은 그대로
        self.assertTrue(rec["id"].startswith("W-"))
        # 옛 판이 원문으로 둔 대기 파일 → 보관소로 옮길 때 가린 글로
        code = ("import sys, json, os; sys.path.insert(0, %r); import javis_wakeup as w\n"
                "p = os.path.join(w.PENDING_DIR, 'old.json'); os.makedirs(w.PENDING_DIR, exist_ok=True)\n"
                "rec = {'id': 'W-old0000001', 'target': 'master', 'task_key': 't9', 'reason': 'token=%s', 'payload': {'x': 'password: %s'}}\n"
                "open(p, 'w').write(json.dumps(rec))\n"
                "st, dest = w._park_unconfirmed(p, rec); print(st); print(open(dest).read())") % (BIN, sec, sec)
        r = subprocess.run([sys.executable, "-B", "-c", code], env=env, capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue(r.stdout.startswith("parked"), r.stdout)
        self.assertNotIn(sec, r.stdout)
        self.assertIn("W-old0000001", r.stdout)

    def test_state_ledger_actor_masked(self):
        import javis_state_ledger as L
        p = os.path.join(tempfile.mkdtemp(prefix="scrubfloor-sl-"), "STATE_LEDGER.jsonl")
        line = L.append_record("note" if "note" in L.TYPES else sorted(L.TYPES)[0], "token=Ab3Kq9Zz1234", {}, path=p)
        self.assertNotIn("Ab3Kq9Zz1234", line)

    def test_hud_archive_masked(self):
        import javis_hud_bridge as H
        fr = {"t": "fx", "kind": "blocked", "task": "deploy token=Ab3Kq9Zz1234", "key": "main@surface:5", "pct": 40}
        m = H._fx_masked(fr)
        self.assertNotIn("Ab3Kq9Zz1234", m["task"])
        self.assertEqual((m["key"], m["pct"], m["kind"]), ("main@surface:5", 40, "blocked"))
        self.assertIn("Ab3Kq9Zz1234", fr["task"])           # 생방송 프레임은 그대로(보관본만)


if __name__ == "__main__":
    unittest.main(verbosity=1)
