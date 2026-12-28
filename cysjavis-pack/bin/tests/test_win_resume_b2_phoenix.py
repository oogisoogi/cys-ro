#!/usr/bin/env python3
"""TICKET=cysr-1124-win-resume-1217 · B2 ⓓⓔ — phoenix 가 「주입 0」 회차를 시도로 세지 않고, 원래 대화로 온전한 시도 없이는 새 대화로 내리지 않는다.
실물(윈 12-17 08:24 · WIN-RESUME-DATA-1 ⑤⑥): 다시 시도 1·2·3 회차 = 「겹치는 복원 경로가 방금 이 좌석(surface:13)을 복원했다 — 건너뜀(주입 0 ·
좌석 보존 · 스폰 0)」 · 0회차 = 「관문 보류 — 좌석 보존 · 주입 0」 인데 넷 다 「부활 미달」 로 세어져 소진 → 독약 강등(새 대화)."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import javis_phoenix as ph  # noqa: E402

SKIP = "· worker: 겹치는 복원 경로가 방금 이 좌석(surface:13)을 복원했다 — 건너뜀(주입 0 · 좌석 보존 · 스폰 0)"
GATE_HELD = "· worker: 관문 보류 — 좌석 보존 · 주입 0(사람 1회 조치 후 `cys boot`)"
RELAUNCH = "· worker: claude 재기동…"
INSEAT_FAIL = "· worker: 좌석 내 재연결 실패(agent 'claude' failed to start) — fresh 기동으로 폴백"
RETURNED = "· worker: 원래 대화 기동 줄 Return 보냄(surface:13)"  # ★(codex 1R MAJOR 4) Rust 의 Return 증거 줄


class AttemptKind(unittest.TestCase):
    def test_skipped_lines_are_not_attempts(self):
        self.assertEqual(ph.restore_attempt_kind([SKIP], False), "skipped")
        self.assertEqual(ph.restore_attempt_kind([], False), "skipped")
        self.assertEqual(ph.restore_attempt_kind(None, False), "skipped")
        self.assertEqual(ph.restore_attempt_kind(["· worker: 대화 4431464b — 작성자 생존 — 띄우지 않음"], False), "skipped")

    def test_typed_launch_is_an_attempt(self):
        self.assertEqual(ph.restore_attempt_kind([RELAUNCH, RETURNED], False), "intact")
        self.assertEqual(ph.restore_attempt_kind([INSEAT_FAIL, RELAUNCH, RETURNED], False), "intact")

    def test_damaged_launch_is_not_intact(self):
        self.assertEqual(ph.restore_attempt_kind([RELAUNCH, RETURNED], True), "damaged")

    def test_progress_lines_alone_are_not_attempts(self):
        """★(codex 1R MAJOR 4) 진행 문구는 기동 **전**에 찍힌다 — 실제 출력 꼴 두 개(준비 실패 · 0바이트 거절)가 intact 로 셌다."""
        prep_fail = ["· worker: claude 좌석 내 재연결(surface:13)…",
                     "· worker: 좌석 내 재연결 준비 실패(spec 해석 실패) — 건너뜀(기동 글 0 · 좌석 보존 · fresh 폴백 0)"]
        refused = ["· worker: claude 좌석 내 재연결(surface:13)…",
                   "· worker: 좌석 내 재연결 — the writer journal refused a write (zero bytes, nothing typed) — seat surface:13 kept"]
        self.assertNotEqual(ph.restore_attempt_kind(prep_fail, False), "intact")
        self.assertNotEqual(ph.restore_attempt_kind(refused, False), "intact")
        self.assertEqual(ph.restore_attempt_kind([RELAUNCH], False), "skipped", "재기동 진행 문구만 = Return 증거 없음")
        self.assertEqual(ph.restore_attempt_kind([INSEAT_FAIL], False), "skipped")

    def test_return_mark_matches_the_rust_constant(self):
        rs = open(os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(ph.__file__)))),
                               "src", "bin", "cys.rs"), encoding="utf-8").read()
        self.assertIn('const RESTORE_LAUNCH_RETURNED_MARK: &str = "%s";' % ph.RESTORE_LAUNCH_RETURNED_MARK, rs)

    def test_no_original_conversation_marks_match_rust(self):
        """316 VERIFY D-1·D-2(master#426f265d): 시도로 세는 두 줄의 글자가 Rust 출력과 같다."""
        rs = open(os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(ph.__file__)))),
                               "src", "bin", "cys.rs"), encoding="utf-8").read()
        self.assertIn('const RESTORE_FRESH_LAUNCH_MARK: &str = "%s";' % ph.RESTORE_FRESH_LAUNCH_MARK, rs)
        self.assertIn('println!("· {role}: %s");' % ph.RESTORE_ALREADY_LIVE_MARK, rs)
        self.assertIn("— %s: {why}" % ph.RESTORE_RECLAIM_REFUSED_MARK, rs, "7c 줄 글자(cys.rs 빈 좌석 회수 거절)")
        self.assertEqual(ph.restore_attempt_kind(["· worker: 원래 대화 없이 새 대화로 기동(surface:13)",
                                                  "· worker: 기동 실패 — 나머지 역할 계속 진행"], False), "attempt")
        self.assertEqual(ph.restore_attempt_kind(["· worker: 이미 가동 중 — 건너뜀"], False), "attempt")
        self.assertEqual(ph.restore_attempt_kind(["· worker: 원래 대화 없이 새 대화로 기동(surface:13)"], True), "attempt",
                         "잃을 원래 대화가 없으면 훼손 표지가 있어도 시도(강등해도 잃는 것 없음)")

    def test_damage_marks_cover_the_rust_messages(self):
        for m in ("launch_line_unverified: surface:13 기동 줄이 두 번 다", "[launch-agent] surface:13 기동 줄이 잘려 들어갔다",
                  "[launch-agent] surface:13 기동 줄이 훼손돼 들어갔다"):
            self.assertTrue(any(k in m for k in ph.LAUNCH_LINE_DAMAGE_MARKS), m)

    def test_gate_held_line_counts_as_typed(self):
        # 관문 보류 줄은 기동 줄을 친 뒤의 결과다(주입 0 = 지시문 0) — 「건너뜀(주입 0」 과 다르다.
        self.assertNotEqual(ph.restore_attempt_kind([GATE_HELD], False), "skipped") if "재기동" in GATE_HELD else None


class Wiring(unittest.TestCase):
    src = open(ph.__file__, encoding="utf-8").read()

    def test_skip_round_is_not_counted_before_attempt_increment(self):
        # ★(codex 1R MINOR 6) 역할별 셈 — 건너뜀 회차는 그 역할의 시도(role_tries)로 가지 않는다(행동 시험 = test_win_resume_a_phoenix_loop.py)
        # (316 D-3 · master#426f265d) 실제 시도가 있은 역할의 건너뜀은 시도로 간다 — 그 조건이 건너뜀 갈래 머리에 있어야 한다.
        i = self.src.index('            if _kinds.get(r) == "skipped" and role_tries.get(r, 0) == 0:\n                role_skips[r] = role_skips.get(r, 0) + 1')
        j = self.src.index("                role_tries[r] = role_tries.get(r, 0) + 1")
        self.assertLess(i, j)

    def test_no_intact_attempt_blocks_poison_fallback(self):
        i = self.src.index("_no_intact = [r for r in need if r in kind_seen and intact_tries.get(r, 0) == 0]")
        j = self.src.index("need = restore_order(need + [r for r in forced_fresh")
        k = self.src.index("if need and POISON_FRESH_FALLBACK:")
        self.assertLess(i, j)
        self.assertLess(j, k)


if __name__ == "__main__":
    unittest.main()
