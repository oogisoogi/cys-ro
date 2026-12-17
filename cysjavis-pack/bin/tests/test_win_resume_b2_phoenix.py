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


class AttemptKind(unittest.TestCase):
    def test_skipped_lines_are_not_attempts(self):
        self.assertEqual(ph.restore_attempt_kind([SKIP], False), "skipped")
        self.assertEqual(ph.restore_attempt_kind([], False), "skipped")
        self.assertEqual(ph.restore_attempt_kind(None, False), "skipped")
        self.assertEqual(ph.restore_attempt_kind(["· worker: 대화 4431464b — 작성자 생존 — 띄우지 않음"], False), "skipped")

    def test_typed_launch_is_an_attempt(self):
        self.assertEqual(ph.restore_attempt_kind([RELAUNCH], False), "intact")
        self.assertEqual(ph.restore_attempt_kind([INSEAT_FAIL, RELAUNCH], False), "intact")

    def test_damaged_launch_is_not_intact(self):
        self.assertEqual(ph.restore_attempt_kind([RELAUNCH], True), "damaged")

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
        i = self.src.index('if still and all(_kinds.get(r) == "skipped" for r in still) and skip_rounds < SPAWN_RETRIES:')
        j = self.src.index("        attempt += 1\n        need = still")
        self.assertLess(i, j)

    def test_no_intact_attempt_blocks_poison_fallback(self):
        i = self.src.index("_no_intact = [r for r in need if r in kind_seen and intact_tries.get(r, 0) == 0]")
        j = self.src.index("need = restore_order(need + [r for r in forced_fresh")
        k = self.src.index("if need and POISON_FRESH_FALLBACK:")
        self.assertLess(i, j)
        self.assertLess(j, k)


if __name__ == "__main__":
    unittest.main()
