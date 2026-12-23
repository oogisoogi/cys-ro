#!/usr/bin/env python3
"""check-help-api-host.py — 판정(순수)과 끝 코드. 네트워크 0."""
import importlib.util
import io
import pathlib
import unittest
from contextlib import redirect_stderr, redirect_stdout

P = pathlib.Path(__file__).resolve().parent.parent / "check-help-api-host.py"
spec = importlib.util.spec_from_file_location("check_help_api_host", P)
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

OURS = b'{"id":null,"ok":false,"error":"not_found","message":"x"}'


class T(unittest.TestCase):
    def rc(self, reply, argv=()):
        def fake(url):
            self.url = url
            if isinstance(reply, Exception):
                raise reply
            return reply
        old, m.fetch = m.fetch, fake
        try:
            with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
                return m.main(list(argv))
        finally:
            m.fetch = old

    def test_our_server(self):
        self.assertEqual(self.rc((404, "application/json", OURS)), 0)
        self.assertEqual(self.url, m.base_from_source() + m.PROBE)

    def test_site_404_page_is_red(self):
        self.assertEqual(self.rc((404, "text/html", b"<!doctype html>")), 1)
        self.assertEqual(self.rc((200, "text/html", b"<!doctype html>")), 1)
        self.assertEqual(self.rc((404, "application/json", b'{"error":"other"}')), 1)
        self.assertEqual(self.rc((404, "application/json", b"[]")), 1)

    def test_unmeasured_is_not_pass(self):
        self.assertEqual(self.rc(OSError("x")), 2)
        self.assertEqual(self.rc((404, "application/json", OURS), ["--nope"]), 2)


if __name__ == "__main__":
    unittest.main()
