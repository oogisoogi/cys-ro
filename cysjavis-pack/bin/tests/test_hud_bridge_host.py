#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""TICKET=cysr-1127-hud-host-1225 · 이름 바꿔치기(DNS rebinding)를 한 바깥 웹 쪽이 오피스 브리지에서 토큰과 창 글자를 못 읽는다.
진짜 브리지를 임시 포트 · 임시 HOME · 임시 HUD_STATE_DIR · 가짜 HUD_CYS_BIN 으로 띄운다(라이브 데몬 무접촉).
실행: python3 test_hud_bridge_host.py"""
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "javis_hud_bridge.py")
GOOD = ["127.0.0.1:{p}", "localhost:{p}", "[::1]:{p}", "LocalHost.:{p}", "127.0.0.1", "localhost:9"]
BAD = ["evil.example:{p}", "evil.example", "127.0.0.1.evil.example:{p}", "localhost.evil.example", "", "[::1]evil.example", "192.168.0.7:{p}"]
CALLS = [("GET", "/"), ("GET", "/world"), ("GET", "/peek?key=hq@surface:1"), ("GET", "/stream"), ("POST", "/command"),
         ("OPTIONS", "/command"), ("GET", "/health"), ("GET", "/history"), ("GET", "/skills")]


class Host(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        t = cls.tmp = tempfile.mkdtemp()
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            cls.port = s.getsockname()[1]
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith(("CYS", "CMUX", "HUD_", "JAVIS"))}
        env.update(HOME=t, USERPROFILE=t, HUD_PORT=str(cls.port), HUD_STATE_DIR=os.path.join(t, "state"),
                   HUD_CYS_BIN=os.path.join(t, "no-cys"), JAVIS_ROOT=os.path.join(t, "jr"))
        cls.log = open(os.path.join(t, "log"), "wb")
        cls.p = subprocess.Popen([sys.executable, "-B", SCRIPT], env=env, stdin=subprocess.DEVNULL, stdout=cls.log, stderr=cls.log)
        end = time.time() + 30
        while time.time() < end:
            try:
                if call("GET", "/health", "127.0.0.1", cls.port)[0] == 200:
                    return
            except OSError:
                time.sleep(0.1)
        cls.tearDownClass()               # 준비가 실패하면 unittest 가 안 불러 준다 — 안 끄면 브리지가 부모 없이 남는다
        raise AssertionError("브리지가 안 뜸")

    @classmethod
    def tearDownClass(cls):
        cls.p.kill()
        cls.p.wait()
        cls.log.close()
        shutil.rmtree(cls.tmp, ignore_errors=True)

    def token(self):
        with open(os.path.join(self.tmp, "state", "token"), encoding="utf-8") as f:
            return f.read()

    def test_other_names_get_nothing(self):
        token = self.token()
        self.assertEqual(len(token), 32)
        for host in BAD:
            for method, path in CALLS:
                with self.subTest(host=host, call=path, method=method):
                    code, body = call(method, path, host.format(p=self.port), self.port, token)
                    self.assertEqual((code, body), (403, "bad host"))

    def test_this_computer_still_works(self):
        want = {"/command": 400, "/": 200, "/world": 200, "/stream": 200, "/health": 200, "/history": 200, "/skills": 200}
        for host in [*GOOD, None]:
            for method, path in CALLS:
                with self.subTest(host=host, call=path, method=method):
                    code, body = call(method, path, host and host.format(p=self.port), self.port, self.token())
                    self.assertNotEqual(body, "bad host")
                    self.assertEqual(code, 403 if path == "/command" and method == "OPTIONS" or path.startswith("/peek") else want[path])
                    if path == "/":
                        self.assertIn(self.token(), body)
                    if path.startswith("/peek"):      # 토큰은 맞고 그런 창이 없다 = 관문을 지나 안까지 갔다
                        self.assertIn("bad_key", body)

    def test_office_page_and_daemon_shapes(self):
        raw = "GET /world HTTP/1.1\r\nHost: 127.0.0.1:%d\r\nOrigin: tauri://localhost\r\nConnection: close\r\n\r\n" % self.port
        self.assertIn("Access-Control-Allow-Origin: tauri://localhost", send(raw, self.port))
        raw = "GET /health HTTP/1.1\r\nHost: 127.0.0.1:%d\r\nConnection: close\r\nAccept: */*\r\n\r\n" % self.port      # src/lib.rs 가 보내는 꼴
        self.assertIsInstance(json.loads(send(raw, self.port).split("\r\n\r\n", 1)[1]), dict)

    def test_two_hosts(self):
        raw = "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nHost: evil.example\r\n\r\n"
        self.assertTrue(send(raw, self.port).startswith("HTTP/1.0 403"))


def send(raw, port):
    """끝까지(흘려보내는 /stream 은 첫 덩이까지) 받은 글."""
    with socket.create_connection(("127.0.0.1", port), timeout=20) as s:
        s.sendall(raw.encode())
        out = b""
        while chunk := s.recv(65536):
            out += chunk
            if b"text/event-stream" in out:
                break
    return out.decode("utf-8", "replace")


def call(method, path, host, port, token=""):
    raw = "%s %s HTTP/1.1\r\n%sX-HUD-Token: %s\r\n\r\n" % (method, path, "" if host is None else "Host: %s\r\n" % host, token)
    got = send(raw if method != "POST" else raw.replace("\r\n\r\n", "\r\nContent-Length: 0\r\n\r\n"), port)
    head, _, body = got.partition("\r\n\r\n")
    return int(head.split()[1]), body


if __name__ == "__main__":
    unittest.main()
