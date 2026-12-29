"""윈 전용 두 종료 길의 배선 검사. 저장소의 원문만 읽는다."""
from pathlib import Path
import unittest


ROOT = Path(__file__).resolve().parents[2]


def body(path, name):
    head, code = (ROOT / path).read_text(encoding="utf-8").split(f"fn {name}(", 1)
    indent = head.rsplit("\n", 1)[-1]
    return "\n".join(line.split("//")[0] for line in code.split("\n" + indent + "}", 1)[0].splitlines())


class WindowsUpdate(unittest.TestCase):
    # 이전에는 지우기 실패를 버리고 그대로 PID를 찾아 강제 종료했다.
    def cysr_1129_c2_stop_before_kill(self):
        stop = body("src/bin/cys.rs", "rotate_stop_only")
        self.assertIn("deleted.is_err() && wt::cysd_task_absent()", stop)
        delete = stop.index("wt::delete_cysd_task()")
        check = stop.index("wt::task_delete_outcome(", delete)
        note = stop.index("outcome.record(", check)
        self.assertIn("if TXN_CHILD.get().is_some() || outcome.notice().is_none() {", stop[check:note])  # 손으로 부른 정지에는 갱신 안내를 안 적는다
        hold = stop.index("if let Some(text) = outcome.notice()", note)
        self.assertIn("갱신 보류 — {text}", stop[hold:stop.index("request_on(")])
        self.assertIn("return ROTATE_RC_DAEMON;", stop[hold:stop.index("request_on(")])
        self.assertLess(stop.index("request_on("), stop.index('"taskkill"'))

    # 이전에는 S7 실패 뒤 러너가 다시 부르는 rotate도 같은 데몬을 내릴 수 있었다.
    def cysr_1129_c2_restart_old(self):
        runner = body("src/update/runner.rs", "restart_old_and_defer")
        self.assertLess(runner.index("self.ops.start_old("), runner.index("Kind::Deferred"))
        self.assertIn("self.rotate(&exe, false)", body("src/update/realops.rs", "start_old"))
        rotate = body("src/bin/cys.rs", "run_rotate")
        before_install = rotate[:rotate.index('run(&["daemon", "install"])')]
        self.assertIn("if win_old_still_up(", before_install)
        self.assertIn("return 0;", before_install.split("win_old_still_up(", 1)[1].split("current_exe()", 1)[0])


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(WindowsUpdate(n) for n in dir(WindowsUpdate) if n.startswith("cysr_1129_c2_"))


if __name__ == "__main__":
    unittest.main()
