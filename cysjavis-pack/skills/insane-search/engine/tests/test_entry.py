"""엔진이 어느 폴더에서 어떻게 불려도 켜지는가 — 윈 동봉 파이썬은 현재 폴더를 경로에 넣지 않는다(-P 로 같은 조건).

Run:  python3 engine/tests/test_entry.py
"""
import os
import subprocess
import sys
import tempfile

ENGINE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def test_engine_starts_by_folder_path_without_cwd_on_path():
    flag = ["-P"] if sys.version_info >= (3, 11) else []
    for target in (ENGINE, os.path.join(ENGINE, "__main__.py")):
        r = subprocess.run([sys.executable, "-B", *flag, target, "--help"], cwd=tempfile.gettempdir(),
                           stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", timeout=60)
        assert r.returncode == 0 and "WAF-profile fetch chain" in r.stdout, (target, r.returncode, r.stderr[-300:])


if __name__ == "__main__":
    test_engine_starts_by_folder_path_without_cwd_on_path()
    print("ok")
