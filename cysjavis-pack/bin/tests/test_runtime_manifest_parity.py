#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_runtime_manifest_parity.py — mac·Windows 두 레인의 runtime-manifest 동일 스키마 파리티.

★왜 이 검체가 필요한가(master 판정 2026-09-04 D3 · 검체 1):
  두 OS 는 매니페스트를 **다른 자리에서·다른 트리로** 만든다 —
    · mac : `scripts/build-macos-signed.sh` 가 **.app 트리**에서(서명 직전 창).
            소스 트리로 뜨면 낡는다(inside-out 재서명·심링크 역참조·dedup 이 뒤따르기 때문).
    · Win : 인라인 prep 말미에서 **소스 트리**로(재서명·역참조가 없는 레인).
  생성 지점이 갈리면 스키마도 조용히 갈릴 수 있고, 그러면 판독기(preflight C80 · 릴리스
  게이트 ⑧)가 한쪽 레인에서만 동작하는 상태가 무증상으로 산다. 그 드리프트를 여기서 막는다.

봉인하는 것
  ① 같은 생성기 — 두 레인이 **동일한 `javis_runtime_seal.py emit`** 을 부른다(배선 판독).
  ② 같은 스키마 — mac 형상(심링크 다수)·Windows 형상(.exe·심링크 0)에서 뜬 두 산출이
     최상위 키 집합·schema 버전·항목 값 형태가 완전히 같다.
  ③ 같은 파일명 — 두 레인의 산출 파일명과 Rust 상수 `RUNTIME_MANIFEST` 의 basename 이 일치.
     (이름이 갈리면 판독기가 파일을 못 찾아 조용히 SKIP 된다 — 가장 비싼 무증상 실패다.)
  ④ 판독기 대칭 — 한쪽 형상에서 뜬 매니페스트를 다른 형상 트리에 대면 반드시 불일치를 낸다
     (스키마가 같다는 것이 "아무 트리나 통과한다"는 뜻이 아님을 못박는다).

파일 부재는 SKIP 이 아니라 실패다 — 배선이 사라진 것이 이 검체가 잡아야 할 사고다.

    python3 cysjavis-pack/bin/tests/test_runtime_manifest_parity.py
"""
import json
import os
import shutil
import sys
import re
import tempfile
import unittest

TESTS_DIR = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.dirname(TESTS_DIR)
REPO = os.path.dirname(os.path.dirname(BIN))
sys.path.insert(0, BIN)

import javis_runtime_seal as rs  # noqa: E402

TOOL_REL = "cysjavis-pack/bin/javis_runtime_seal.py"
MAC_WIRING = os.path.join(REPO, "scripts", "build-macos-signed.sh")
# 봉인 생성기 **emit** 호출 1건(하위 명령까지) — 경로만 묻던 종전 단언의 구멍을 막는다.
EMIT_CALL_RE = re.escape(TOOL_REL) + r"\s+emit\b"
WIN_WIRING = [os.path.join(REPO, ".github", "workflows", "release.yml"),
              os.path.join(REPO, ".github", "workflows", "windows-build.yml")]
APP_BUNDLE_RS = os.path.join(REPO, "src", "app_bundle.rs")


def read(p):
    with open(p, encoding="utf-8") as f:
        return f.read()


def mac_lane_parts():
    """mac 레인 = **진입 스크립트 + 그것이 source 하는 lib 들**. [(경로, 본문)] 로 돌려준다.

    ★재조준(TICKET=v110-integ · 2026-09-20): fix/v110-mac-x64 14964bf2 가 비-Apple 단계
    (봉인 생성기 호출 포함)를 `scripts/lib/mac-bundle-common.sh` 로 옮겼다. 진입 스크립트 **본문만**
    읽던 종전 판독은 그 순간 호출을 못 봐 세 시험이 적색이 됐다 — 제품 결함이 아니라
    **간접참조가 정적 가드를 눈 멀게 한 것**이다. 검사식은 그대로 두고(무엇이 있어야 하는가는
    안 바꿨다) **읽는 범위만** 실제 레인 모양으로 맞춘다.

    lib 목록을 손으로 적지 않는다 — 진입 스크립트의 `. <경로>` / `source <경로>` 줄에서 파생한다
    (lib 이름이 또 바뀌어도 따라간다). 적은 경로가 실재하지 않으면 **실패**다(fail-closed —
    없는 파일을 조용히 건너뛰면 그 자리가 다시 무검증이 된다).
    """
    entry = read(MAC_WIRING)
    parts = [(MAC_WIRING, entry)]
    for line in entry.split("\n"):
        t = line.strip()
        if t.startswith("#"):
            continue
        m = re.match(r"^(?:\.|source)\s+(\S+)", t)
        if not m:
            continue
        rel = m.group(1).strip('"\'')
        if "$" in rel:          # 변수가 든 경로는 정적으로 풀 수 없다 — 따로 본다
            continue
        path = rel if os.path.isabs(rel) else os.path.join(REPO, rel)
        assert os.path.isfile(path), "mac 진입 스크립트가 source 하는 파일이 없다: %s" % rel
        parts.append((path, read(path)))
    return parts


def mac_lane_text():
    return "\n".join(t for _, t in mac_lane_parts())


class ManifestSchemaParityTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="rtman-parity-")
        # mac 형상 — 심링크가 여럿(배송본 실측 158개)이고 확장자가 없다.
        self.mac = os.path.join(self.tmp, "mac", "runtime")
        os.makedirs(os.path.join(self.mac, "node", "bin"))
        os.makedirs(os.path.join(self.mac, "node", "lib", "node_modules", "npm", "bin"))
        os.makedirs(os.path.join(self.mac, "python", "bin"))
        self._w(os.path.join(self.mac, "python", "bin", "python3"), "ELF\n", 0o755)
        self._w(os.path.join(self.mac, "node", "lib", "node_modules", "npm", "bin",
                             "npm-cli.js"), "#!/usr/bin/env node\n")
        os.symlink("../lib/node_modules/npm/bin/npm-cli.js",
                   os.path.join(self.mac, "node", "bin", "npm"))
        # Windows 형상 — .exe 확장자, 심링크 0(7z 로 푼 PortableGit·embeddable python).
        self.win = os.path.join(self.tmp, "win", "runtime")
        os.makedirs(os.path.join(self.win, "python"))
        os.makedirs(os.path.join(self.win, "git", "bin"))
        self._w(os.path.join(self.win, "python", "python3.exe"), "MZ\n", 0o755)
        self._w(os.path.join(self.win, "git", "bin", "bash.exe"), "MZ\n", 0o755)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    @staticmethod
    def _w(p, data, mode=0o644):
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(data)
        os.chmod(p, mode)

    # ── ② 같은 스키마 ──────────────────────────────────────────────────
    def test_both_shapes_produce_the_same_schema(self):
        a = rs.build_manifest(self.mac, app_version="0.14.30", source="mac-app")
        b = rs.build_manifest(self.win, app_version="0.14.30", source="win-src")
        self.assertEqual(sorted(a), sorted(b), "최상위 키 집합이 두 레인에서 갈렸다")
        self.assertEqual(a["schema"], b["schema"])
        self.assertEqual(sorted(a["counts"]), sorted(b["counts"]))
        # 항목 값의 형태(키 집합)가 종류별로 같아야 한다.
        def shapes(m):
            out = {}
            for v in m["entries"].values():
                out.setdefault(v["t"], set()).update(v.keys())
            return out
        sa, sb = shapes(a), shapes(b)
        for t in set(sa) & set(sb):
            self.assertEqual(sa[t], sb[t], "항목 종류 %r 의 필드가 두 레인에서 갈렸다" % t)
        # mac 형상에는 심링크가 있고 Windows 형상에는 없다 — 그래도 스키마는 같다(위 단언).
        self.assertGreater(a["counts"]["symlinks"], 0, "mac 픽스처에 심링크가 없다 — 픽스처 결함")
        self.assertEqual(0, b["counts"]["symlinks"], "Windows 픽스처에 심링크가 생겼다 — 픽스처 결함")

    def test_serialization_is_valid_json_in_both_lanes(self):
        for root, src in ((self.mac, "mac-app"), (self.win, "win-src")):
            m = rs.build_manifest(root, app_version="0.14.30", source=src)
            parsed = json.loads(rs.dumps(m))
            self.assertEqual(m["digest"], parsed["digest"])
            self.assertEqual(rs.SCHEMA, parsed["schema"])

    # ── ④ 판독기 대칭 — 스키마가 같다고 아무 트리나 통과하지 않는다 ─────
    def test_cross_tree_comparison_must_fail(self):
        mac_m = rs.build_manifest(self.mac)
        d = rs.classify(mac_m, self.win)
        self.assertTrue(d["missing"] and d["added"],
                        "mac 매니페스트를 Windows 트리에 댔는데 불일치가 안 났다 — 판독기 무력")

    # ── ① 같은 생성기 배선 ─────────────────────────────────────────────
    def test_both_lanes_invoke_the_same_generator(self):
        self.assertTrue(os.path.isfile(MAC_WIRING), "mac 배선 파일이 사라졌다: %s" % MAC_WIRING)
        # 레인 = 진입 스크립트 + source 되는 lib(위 mac_lane_parts 주석 참조).
        mac = mac_lane_text()
        self.assertIn(TOOL_REL, mac, "mac 빌드가 봉인 생성기를 부르지 않는다")
        # ★강화(TICKET=v110-integ 뮤테이션 MP1 실측): 종전 단언은 `TOOL_REL 이 있다` + `emit 이
        #   어딘가 있다` 두 조각이라, 같은 lib 에 `… javis_runtime_seal.py verify` 줄이 함께 있으면
        #   **emit 호출만 지워도 초록**이었다(MP1 SURVIVED). 하위 명령을 붙여 **emit 호출 자체**를 묻는다.
        self.assertRegex(mac, EMIT_CALL_RE,
                         "mac 레인에 봉인 생성기 **emit** 호출이 없다(verify 줄만으로는 배선이 아니다)")
        for p in WIN_WIRING:
            self.assertTrue(os.path.isfile(p), "Windows 배선 파일이 사라졌다: %s" % p)
            src = read(p)
            self.assertIn(TOOL_REL, src, "%s 가 봉인 생성기를 부르지 않는다" % os.path.basename(p))
            self.assertIn("emit", src)

    def test_mac_generates_from_the_app_tree_not_the_source_tree(self):
        """★생성 지점 회귀 핀. mac 에서 소스 트리(src-tauri/runtime)로 뜨면 해시가 낡는다 —
        재서명·심링크 역참조·dedup 이 그 뒤에 오기 때문이다(2026-09-04 실측으로 확정)."""
        # 창(window)은 **호출이 실제로 적힌 파일 안에서** 뜬다 — 합친 글에서 뜨면 파일 경계를
        # 넘어 남의 줄을 근거로 삼을 수 있다.
        # 창(window)은 **emit 호출이 실제로 적힌 파일 안에서, 그 호출 자리에서** 뜬다 —
        # 합친 글에서 뜨면 파일 경계를 넘고, TOOL_REL 첫 등장에서 뜨면 verify 줄을 근거로 삼는다
        # (MP1 이 그 틈으로 살아남았다).
        hit = [(path, text, m) for path, text in mac_lane_parts()
               for m in [re.search(EMIT_CALL_RE, text)] if m]
        self.assertTrue(hit, "mac 레인(진입+lib) 어디에도 봉인 생성기 emit 호출이 없다")
        path, text, m = hit[0]
        window = text[m.start():m.start() + 400]
        self.assertIn("Contents/Resources/runtime", window,
                      "mac emit 이 .app 트리를 대상으로 하지 않는다 — 낡은 해시가 배송된다")
        self.assertNotIn("--root src-tauri/runtime", window,
                         "mac emit 이 소스 트리를 대상으로 한다 — 서명·dedup 뒤 어긋난다")

    # ── ③ 같은 파일명 (Rust 상수까지) ───────────────────────────────────
    def test_manifest_basename_is_identical_everywhere(self):
        name = rs.MANIFEST_BASENAME
        self.assertEqual("runtime-manifest.json", name)
        self.assertIn(name, mac_lane_text(), "mac 산출 파일명이 다르다")
        for p in WIN_WIRING:
            self.assertIn(name, read(p), "%s 산출 파일명이 다르다" % os.path.basename(p))
        self.assertTrue(os.path.isfile(APP_BUNDLE_RS), "app_bundle.rs 가 사라졌다")
        rust = read(APP_BUNDLE_RS)
        self.assertIn('RUNTIME_MANIFEST: &str = "Resources/%s"' % name, rust,
                      "Rust 상수의 파일명이 생성기와 갈렸다 — 판독기가 파일을 못 찾는다")

    # ── ⑤ 설치본 검체가 **방금 설치한 트리**를 보는가 (R1 codex #9) ───────
    def test_windows_install_probe_is_pinned_to_the_installer_contract_path(self):
        """LOCALAPPDATA 재귀 검색의 첫 cysd.exe 를 쓰면 잔존 설치를 검증할 수 있다 —
        초록이 거짓이 되는 무증상 오검증이다. 매니페스트 실기 검증과 그 앞의 설치 스텝은
        installer 계약 경로(%LOCALAPPDATA%\\cys · installMode=currentUser + NSIS 훅 ⓪-b 폴더 고정 ·
        productName 이 cysr 여도 이 자리)와
        버전 마커 동일성(cys-installed-version.txt == 이번 빌드)으로 고정돼야 한다."""
        wb = os.path.join(REPO, ".github", "workflows", "windows-build.yml")
        self.assertTrue(os.path.isfile(wb), "windows-build.yml 이 사라졌다")
        src = read(wb)
        i = src.find("- name: 자기완결 검증")
        j = src.find("- name: PTY 스모크")
        self.assertGreater(i, 0, "설치 스텝이 사라졌다 — 검체의 앵커가 없다")
        self.assertGreater(j, i, "PTY 스모크가 설치 스텝 뒤에 없다 — 스텝 순서 회귀")
        # 주석은 빼고 **실행되는 줄**만 센다 — 설명문에 이름이 적혀 있다고 배선은 아니다.
        window = "\n".join(l for l in src[i:j].split("\n") if not l.lstrip().startswith("#"))
        self.assertNotIn('Get-ChildItem "$env:LOCALAPPDATA" -Recurse', window,
                         "설치본 검체가 재귀 검색으로 되돌아갔다 — 잔존 설치를 검증할 수 있다")
        self.assertIn("Join-Path $env:LOCALAPPDATA 'cys'", window,
                      "installer 계약 경로(%LOCALAPPDATA%\\cys)로 고정돼 있지 않다")
        self.assertEqual(2, window.count("cys-installed-version.txt"),
                         "두 스텝 모두 버전 마커로 동일성을 확인해야 한다(방금 설치한 트리인가)")
        self.assertIn("CYS_INSTALL_DIR", window,
                      "매니페스트 검증 스텝이 앞 스텝의 확정값을 받지 않는다 — 두 스텝이 다른 트리를 볼 수 있다")
        # 마커 대조는 '있는지'가 아니라 '이번 빌드 버전과 같은지'여야 한다.
        self.assertEqual(2, window.count("$markerVer -ne $expVer"),
                         "마커 존재만 보고 값을 대조하지 않으면 잔존 설치를 걸러내지 못한다")

    # ── ⑥ 같은 결함 계급을 **레인 전체**에서 봉인 (master 판정 2026-09-04) ──
    def test_no_step_in_the_windows_lane_searches_for_the_install_recursively(self):
        """#9 는 두 스텝만 지목했지만 결함 계급은 레인 전체의 것이다 — 나머지 스모크 스텝들도
        같은 재귀 검색을 쓰고 있었다(PTY·T3·T4·T4-14·T4-15·T5·T6 7곳). 한 곳이라도 남으면
        그 스텝의 초록이 '잔존 설치를 봤을 수도 있는 초록'이 된다. 레인 전체에서 0 을 못 박는다."""
        src = read(os.path.join(REPO, ".github", "workflows", "windows-build.yml"))
        code = "\n".join(l for l in src.split("\n") if not l.lstrip().startswith("#"))
        self.assertNotIn('Get-ChildItem "$env:LOCALAPPDATA" -Recurse', code,
                         "설치 트리를 재귀 검색하는 스텝이 남아 있다 — 잔존 설치를 검증할 수 있다")
        # 확정값 생산은 정확히 1곳(설치 스텝), 소비는 그 뒤 전 스텝.
        self.assertEqual(1, code.count('"CYS_INSTALL_DIR=$dir"'),
                         "설치 경로 확정은 설치 스텝 한 곳에서만 나와야 한다(생산자 단일)")
        self.assertEqual(1, code.count('"CYS_INSTALL_VER=$markerVer"'),
                         "검증된 마커 값 확정도 한 곳에서만 나와야 한다")
        # ★트리거 핀: 이 레인이 수리 브랜치에서 돌지 않으면 위 단언들은 **한 번도 실행되지 않는
        #   문장**이 된다(D4·#10 이 잡은 '0회 실행 게이트'와 같은 계급 — master 판정 2026-09-04).
        trig = "\n".join(l for l in src.split("jobs:")[0].split("\n")
                         if not l.lstrip().startswith("#"))   # 주석 제외 — 아래 ⑦과 같은 이유
        self.assertIn("'fix/**'", trig,
                      "windows-build 가 fix/** 에서 돌지 않는다 — 수리 레인의 Windows 변경이 "
                      "태그 레인에 가서야 드러난다")
        consumers = code.count("$dir = $env:CYS_INSTALL_DIR")
        # (0.14.49) floor 7 -> 10 = today's exact count incl. T5c (HUD bridge native-code-page step) — dropping it fails.
        self.assertGreaterEqual(consumers, 10,
                                "확정값을 받는 스텝이 10곳 미만이다 — 어딘가 자체 탐색으로 돌아갔거나 스텝이 빠졌다")
        # 소비 스텝은 전부 **그 사이 설치본이 바뀌지 않았음**까지 확인해야 한다.
        self.assertEqual(consumers - 1, code.count("-ne $env:CYS_INSTALL_VER"),
                         "확정값을 받고도 마커 동일성을 확인하지 않는 스텝이 있다 "
                         "(매니페스트 검증 스텝 1곳만 자체 SOT 대조를 쓴다)")

    # ── ⑦ Windows 실기 두 레인이 **수리 브랜치에서 돈다** (master 판정 2026-09-04) ──
    def test_both_windows_lanes_run_on_the_fix_branches(self):
        """`fix/**` 가 빠지면 수리 레인의 Windows 변경은 **태그 시점에야** 처음 검증된다 —
        되돌리는 비용이 가장 비싼 자리에서 처음 드러난다는 뜻이다. 실제로 windows-build 를
        편입하자마자(`153b1d1`) 첫 실발화가 실회귀 1건을 잡았다(좁은 인코딩 → `16d2341`).
        windows-health 도 같은 계급이라 함께 못 박는다.

        ★이 단언의 더 나은 장기 거처는 `run_bootstrap_health.py` 의 **H-WIN-11**(Windows CI 잡
        계약 자기검증 — '조건부 잡 = 돌지 않는 초록' 교리를 이미 지킨다)이다. 그 파일이 세 레인에서
        각각 다르게 진화 중이라(블롭 3종 상이) 통합 충돌면을 만들지 않으려고 여기 두었다 —
        통합 후 H-WIN-11 로 옮기는 것이 옳다(master 보고 완료)."""
        for name in ("windows-build.yml", "windows-health.yml"):
            p = os.path.join(REPO, ".github", "workflows", name)
            self.assertTrue(os.path.isfile(p), "%s 가 사라졌다" % name)
            head = read(p).split("jobs:")[0]          # 트리거 절만 본다(잡 본문 오탐 차단)
            # ★주석을 먼저 걷어낸다. 이 절의 롤백 안내 주석에 `'fix/**'` 문자열이 그대로 들어
            #   있어서, 걷어내지 않으면 **트리거를 지워도 통과**한다(실측으로 이 구멍을 봤다 —
            #   "설명문에 이름이 있다 = 배선됐다"는 착각의 재발).
            code = "\n".join(l for l in head.split("\n") if not l.lstrip().startswith("#"))
            self.assertIn("'fix/**'", code,
                          "%s 가 fix/** 에서 돌지 않는다 — 수리 레인의 Windows 변경이 "
                          "태그 레인에 가서야 드러난다" % name)

    # ── ⑧ 두 Windows 레인이 **같은 고정 pip** 를 싣는다 (TICKET=cysr-1110-winseal · master#da756888) ──
    def test_both_windows_lanes_pin_the_same_pip(self):
        """설치기는 runtime 을 지우지 않고 **덮어** 펼친다(installer.nsi Section Install 의 File /a ·
        통째 삭제는 언인스톨뿐). 그래서 판과 판 사이에 runtime 안 파일 **목록**이 바뀌면 옛 판 파일이
        남고 봉인이 「추가」로 센다. 다른 런타임(Git·Python·uv·node)은 판이 고정인데 pip 만
        `get-pip.py` 최신을 받았다 — 1.1.8·1.1.9 릴리스 = pip 26.2.1 · 1.1.10 windows-build
        39679438763 = 26.2.2 → 윈 실기 「추가 28」(옛 pip-26.2.1.dist-info) · 업그레이드 사용자 전원.
        get-pip 호출마다 `pip==X.Y.Z` 가 있어야 하고(미고정 재등장 = 적), 두 레인의 판이 같아야 한다."""
        pins = {}
        for p in WIN_WIRING:
            code = "\n".join(l for l in read(p).split("\n") if not l.lstrip().startswith("#"))
            calls = [l for l in code.split("\n") if re.search(r"python3?\.exe\S*\s+\S*get-pip\.py", l)]
            name = os.path.basename(p)
            self.assertTrue(calls, "%s 에 get-pip 실행 줄이 없다 — 배선이 사라졌다" % name)
            for l in calls:
                m = re.search(r"[\"']?pip==(\d+\.\d+(?:\.\d+)?)[\"']?", l)
                self.assertIsNotNone(m, "%s 의 get-pip 가 pip 판을 고정하지 않는다(최신을 받는다): %s"
                                     % (name, l.strip()))
                pins.setdefault(name, set()).add(m.group(1))
        got = set().union(*pins.values())
        self.assertEqual(1, len(got), "두 Windows 레인의 pip 고정 판이 갈렸다: %r" % pins)

    def test_both_windows_lanes_send_new_packages_to_the_user_folder(self):
        """1.1.25(win-seal-1222) — 동봉 파이썬의 pip.ini·EXTERNALLY-MANAGED 는 두 레인이 같은 바이트로, get-pip 뒤 · 봉인 앞에 놓는다.
        뒤바뀌면 pip 자신이 사용자 폴더로 가거나(앞), 두 파일이 봉인 「추가」 로 잡힌다(뒤)."""
        lines = {}
        for p in WIN_WIRING:
            code = [l.strip() for l in read(p).split("\n") if not l.lstrip().startswith("#")]
            name = os.path.basename(p)
            at = {}
            for tail in ('"$RT/python/pip.ini"', '"$RT/python/Lib/EXTERNALLY-MANAGED"'):
                hit = [i for i, l in enumerate(code) if l.startswith("printf ") and l.endswith("> " + tail)]
                self.assertEqual(1, len(hit), "%s: %s 를 쓰는 줄이 하나가 아니다" % (name, tail))
                at[tail] = hit[0]
                lines.setdefault(tail, set()).add(code[hit[0]])
            pip = max(i for i, l in enumerate(code) if re.search(r"python3?\.exe\S*\s+\S*get-pip\.py", l))
            seal = min(i for i, l in enumerate(code) if re.search(EMIT_CALL_RE, l))
            self.assertTrue(pip < min(at.values()) and max(at.values()) < seal, "%s: 자리가 어긋났다 %r" % (name, (pip, at, seal)))
            bake = [i for i, l in enumerate(code) if "-m compileall" in l and "--invalidation-mode unchecked-hash" in l]
            self.assertEqual(1, len(bake), "%s: .pyc 를 시각과 무관하게 굽는 줄이 하나가 아니다" % name)
            self.assertTrue(pip < bake[0] < seal, "%s: 굽는 자리가 어긋났다" % name)
            lines.setdefault("compileall", set()).add(code[bake[0]])
        for tail, seen in lines.items():
            self.assertEqual(1, len(seen), "두 레인의 줄이 다르다(%s): %r" % (tail, seen))
        ini = next(iter(lines['"$RT/python/pip.ini"']))
        self.assertIn("[install]\\nuser = true", ini)
        self.assertIn("[global]\\nbreak-system-packages = true", ini)

    def test_windows_lane_ships_the_manifest_as_a_bundle_resource(self):
        conf = os.path.join(REPO, "src-tauri", "tauri.windows.conf.json")
        self.assertTrue(os.path.isfile(conf))
        with open(conf, encoding="utf-8") as f:
            res = json.load(f)["bundle"]["resources"]
        self.assertIn("resources/%s" % rs.MANIFEST_BASENAME, res,
                      "Windows 번들이 매니페스트를 싣지 않는다 — 설치본에 파일이 없다")


if __name__ == "__main__":
    unittest.main(verbosity=2)
