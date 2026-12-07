#!/usr/bin/env python3
"""test_rotate_text_u5 — N10(TICKET=cysr-1122-v0154-low · 판정표 부록 D1 D1-C · 원작자 0.15.4 U5 4af6d1c3f 를 우리 판에 맞춤).

막는 것: master·워커가 `cys-dept rotate` 로 거절되면 끝 문장이 「CSO에 요청하라.」였는데, 우리 CSO 능력 관문은 `cys-dept` 자체를
막는다(role-capability-gate.sh CSO 허용 접두 밖) = 서로를 가리키는 막다른 안내. 거절 끝을 실제로 되는 길 한 문장(앱 상단바
[↻ 재시작])으로 바꾼다. 거절 rc 7·관문 판정은 그대로다(문장만).

줄(각각 시험 하나):
  P1 데몬 답이 master → rc 7 · 접두 「CSO/GUI 전용」 · 새 문장 · 「CSO에 요청하라」 없음
  P2 데몬 답이 worker → 같음
  P3 데몬 답 없음(env 절 강등) · CYS_ROLE=master → 같음
  P4 down 은 바꾸지 않음 → 「CSO에 요청하라.」 그대로 · 새 문장 없음
  P5 CSO 는 여전히 관문 통과 → rc 8(없는 부서 = 관문 뒤 · 아무것도 안 건드림)
  P6 설명서 문장
격리: test_role_authority_shell.py 의 Sandbox(가짜 HOME · env -i · `cys` 대역) — 산 데몬·레인 무접촉.
실행: python3 cysjavis-pack/bin/tests/test_rotate_text_u5.py
"""
import importlib.util
import os
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
PACK = HERE.parents[1]
REPO = PACK.parent
DEPT = PACK / "bin" / "cys-dept"
sys.dont_write_bytecode = True

_spec = importlib.util.spec_from_file_location("role_authority_shell_u5", str(HERE / "test_role_authority_shell.py"))
_ras = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_ras)

S_REFUSAL = ("회전(rotate)은 좌석이 실행하는 명령이 아니다 — 오너가 앱 상단바 [↻ 재시작] 단추(업데이트 뒤에는 상단바 "
             "「데몬 vX · 앱 vY — 세션 보존 중」 배지)를 누르면 본부 데몬과 부서 데몬들이 함께 저장 후 다시 켜지고 좌석이 "
             "복원된다(부서 하나만 고르는 길은 없다).")
S_MANUAL = ("- 데몬을 새로 켜는 길은 앱 하나입니다: 상단바 **[↻ 재시작]** 단추(또는 위 배지 클릭)가 본부 데몬과 부서 데몬들을 함께 "
            "저장한 뒤 다시 켜고 좌석을 복원합니다. 부서 하나만 고르는 길은 없고, 좌석(master·CSO·워커)이 `cys-dept rotate` 로 "
            "대신할 수는 없습니다(master·워커는 exit 7 로 거절되고, CSO 는 능력 관문이 `cys-dept` 를 막습니다).")
PHRASE = "부서 lifecycle mutation은 CSO/GUI 전용"
OLD_ADVICE = "CSO에 요청하라."


@unittest.skipIf(os.name == "nt", "bash 로 cys-dept 를 돌린다")
class RotateRefusalText(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.sb = _ras.Sandbox(Path(self._tmp.name))

    def run_dept(self, verb, role_answer, env_role, daemon_ok=True):
        self.sb.configure(STUB_OUT=role_answer, STUB_RC="0" if daemon_ok else "1", CYS_ROLE=env_role)
        return self.sb.run(["bash", str(DEPT), verb, "x"])

    def assert_new_refusal(self, r):
        self.assertEqual(r.returncode, 7, r.stderr)
        self.assertIn(PHRASE, r.stderr)
        self.assertIn("단일소유 강제", r.stderr)
        self.assertIn(S_REFUSAL, r.stderr)
        self.assertNotIn(OLD_ADVICE, r.stderr, "rotate 거절 끝에 막다른 「CSO에 요청하라」가 남았다")

    def test_p1_master_refused_by_the_daemons_answer(self):
        self.assert_new_refusal(self.run_dept("rotate", "master", "master"))

    def test_p2_worker_refused_by_the_daemons_answer(self):
        self.assert_new_refusal(self.run_dept("rotate", "worker", "worker"))

    def test_p3_refused_by_the_env_clause_when_no_daemon_answers(self):
        self.assert_new_refusal(self.run_dept("rotate", "", "master", daemon_ok=False))

    def test_p4_down_is_not_changed(self):
        r = self.run_dept("down", "master", "master")
        self.assertEqual(r.returncode, 7, r.stderr)
        self.assertIn(PHRASE, r.stderr)
        self.assertIn(OLD_ADVICE, r.stderr)
        self.assertNotIn(S_REFUSAL, r.stderr)

    def test_p5_the_cso_still_passes_the_gate(self):
        r = self.run_dept("rotate", "cso", "cso")
        self.assertEqual(r.returncode, 8, r.stderr)              # 8 = 등록 안 된 부서: 관문 뒤 · 아무것도 안 건드림
        self.assertNotIn("단일소유 강제", r.stderr)


class DocSentences(unittest.TestCase):
    def test_p6_manual(self):
        self.assertIn(S_MANUAL, (REPO / "USER-MANUAL.md").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main(verbosity=2)
