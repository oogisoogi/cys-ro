#!/usr/bin/env python3
"""윈도우 실행 파일의 주 스레드 스택(PE SizeOfStackReserve)이 8MiB 이상인가 — 1.1.30 N12 · TICKET=cysr1130-vendpack-1230.

윈도우는 주 스레드에 기본 1MiB 만 준다(맥 · 리눅스 8MiB). 모자라면 프로그램이 통째로 죽는다(0xC00000FD). `.cargo/config.toml` 의
링크 인자(/STACK:8388608)가 정말 산출물에 실렸는지는 파일 머리에 적힌 값으로만 알 수 있다(RUSTFLAGS 환경값이 있으면 그 줄은 조용히 무시된다).
사용: win_stack_reserve.py <exe>...   (0 = 모두 8MiB 이상 · 1 = 모자람 · 2 = 못 읽음)   |   win_stack_reserve.py --self-test
"""
import struct
import sys

NEED = 8 * 1024 * 1024


def reserve(data):
    """머리의 스택 예약 바이트 · PE 가 아니거나 잘렸으면 None."""
    if len(data) < 0x40 or data[:2] != b"MZ":
        return None
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    opt = pe + 24
    if data[pe:pe + 4] != b"PE\0\0" or opt + 80 > len(data):
        return None
    magic = struct.unpack_from("<H", data, opt)[0]
    return struct.unpack_from({0x20B: "<Q", 0x10B: "<I"}[magic], data, opt + 72)[0] if magic in (0x20B, 0x10B) else None


def self_test():
    def pe(size):
        d = bytearray(0x200)
        d[:2], d[0x80:0x84] = b"MZ", b"PE\0\0"
        struct.pack_into("<I", d, 0x3C, 0x80)
        struct.pack_into("<H", d, 0x80 + 24, 0x20B)
        struct.pack_into("<Q", d, 0x80 + 24 + 72, size)
        return bytes(d)
    ok = [reserve(pe(1 << 20)) == 1 << 20, reserve(pe(NEED)) == NEED, reserve(b"MZ") is None, reserve(pe(NEED)[:0xA0]) is None]
    print("self-test", "OK" if all(ok) else "FAIL %r" % ok)
    return 0 if all(ok) else 1


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    rc = 0 if argv else 2
    for p in argv:
        try:
            with open(p, "rb") as f:
                n = reserve(f.read(4096))
        except OSError as e:
            print("UNREAD %s (%s)" % (p, e))
            rc = 2
            continue
        good = n is not None and n >= NEED
        print("%s %s stack-reserve=%s" % ("OK" if good else "UNREAD" if n is None else "SHORT", p, n))
        rc = max(rc, 0 if good else 2 if n is None else 1)
    return rc


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.exit(main(sys.argv[1:]))
