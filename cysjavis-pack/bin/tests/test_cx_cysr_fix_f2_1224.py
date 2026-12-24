#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-f2-1224 — 임시 팩·가짜 CLI·가상 시계만 사용."""
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
import test_cx_cysr_fix_b1_1224 as b1
import test_cx_cysr_fix_c1_1224 as c1
import test_dept_create_progress as progress
import test_dept_request as requests
from test_team_create_u16 import good_spec, spec_b64

pf, boot, office = b1.pf, b1.boot, c1.office


class Schedule(b1.Scratch):
    def setUp(self):
        super().setUp()
        (self.root / "acl.json").write_bytes(b"{}")
        self.path = self.root / "schedule.json"
        self.raw = b'\xef\xbb\xbf{"jobs":[{"id":"A"}]}'
        self.path.write_bytes(self.raw)
        self.directory = self.root / "schedule.json.lock"
        self.lock = self.root / "schedule.json.cys-lock"
        self.check = pf.Preflight(True, [])
        self.check.repair_via_init_pack = Mock(side_effect=AssertionError("복원 금지"))

    def test_add_during_read(self):
        # Rust writer 대역 — mkdir 이 막혔으면 수리가 끝난 직후 다시 시도한다.
        loads = json.loads
        def add():
            try:
                self.directory.mkdir()
            except FileExistsError:
                return False
            try:
                with self.lock.open("a+b") as f:
                    if not pf._try_lock_nb(f):
                        return False
                    doc = loads(self.path.read_bytes())
                    doc["jobs"].append({"id": "B"})
                    self.path.write_text(json.dumps(doc), encoding="utf-8")
                    return True
            finally:
                self.directory.rmdir()

        attempts = []
        def after_read(data, *args, **kw):
            if data == self.raw[3:].decode() and not attempts:
                attempts.append(add())
            return loads(data, *args, **kw)

        with patch.object(json, "loads", after_read):
            self.assertIsNone(self.check._strip_bom(str(self.path)))
        self.assertTrue(attempts[0] or add())
        self.assertEqual(json.loads(self.path.read_bytes())["jobs"], [{"id": "A"}, {"id": "B"}])

    def test_busy_then_retry(self):
        self.directory.mkdir()
        self.check.c06_json_files()
        self.assertEqual(self.path.read_bytes(), self.raw)
        self.assertTrue(self.check.results[-1]["detail"].startswith("[bom-retry]"))
        self.directory.rmdir()
        with self.lock.open("a+b") as f:
            self.assertTrue(pf._try_lock_nb(f))
            self.check.c06_json_files()
            self.assertEqual(self.path.read_bytes(), self.raw)
            self.assertFalse(self.directory.exists())
        with patch.object(pf, "_lock", None):
            self.check.c06_json_files()
        self.assertEqual(self.path.read_bytes(), self.raw[3:])
        self.directory.mkdir()
        self.check.c06_json_files()
        self.assertEqual(self.check.results[-1]["status"], pf.PASS)

    def test_read_denied_is_not_corruption(self):
        def first_busy(path, mode="r", **kw):
            if path == str(self.path) and mode == "rb":
                raise PermissionError("sharing")
            return open(path, mode, **kw)

        with patch.object(pf, "open", first_busy, create=True), \
                patch.object(self.check, "restore_broken_json", return_value=False) as restore:
            self.check.c06_json_files()
        restore.assert_not_called()
        self.assertTrue(self.check.results[-1]["detail"].startswith("[bom-retry]"))
        self.assertFalse(self.directory.exists())

    def test_win_retry_without_byte_lock(self):
        denied = PermissionError("sharing")
        denied.winerror = 32
        changed = b'{"jobs":[]}'
        replace = os.replace
        def retry(src, dst):
            if self.path.read_bytes() == self.raw:
                raise denied
            replace(src, dst)

        with patch.object(os, "name", "nt"), patch.object(pf, "_try_lock_nb", return_value=None), \
                patch.multiple(pf._lock, _IS_WINDOWS=True, _os_replace=retry,
                               _sleep=lambda _: self.path.write_bytes(changed)), \
                patch.object(os, "replace", retry):
            self.check.c06_json_files()
        self.assertEqual(self.path.read_bytes(), changed)
        self.assertTrue(self.check.results[-1]["detail"].startswith("[bom-retry]"))
        self.assertFalse(self.directory.exists())


class Complete(b1.Dept):
    def reply(self, cmd, timeout):
        if cmd[-1] == "check":
            self.assertTrue(self.marker.exists())
            return next(self.codes), ""
        return 0, ""

    def test_transient(self):
        self.marker.write_text('{"pack_version":"1.1.25"}', encoding="utf-8")
        self.codes = iter([2, 0])
        self.assertEqual(boot._cmd_run_chain(boot._Log()), 0)
        self.assertTrue(self.marker.exists())
        start = self.steps.index("check")
        self.assertEqual(self.steps[start:start+3], ["check", "ping", "check"])

    def test_twice(self):
        self.marker.write_text('{"pack_version":"1.1.25"}', encoding="utf-8")
        self.codes = iter([2, 2])
        self.assertEqual(boot._cmd_run_chain(boot._Log()), boot.EXIT_CHECK)
        self.assertEqual(self.steps.count("check"), 2)
        self.assertFalse(self.marker.exists())


class Bridge(unittest.TestCase):
    def test_cli_timeout(self):
        with patch.object(c1.HB.subprocess, "run", side_effect=subprocess.TimeoutExpired("send", 10)):
            self.assertEqual(c1.post("A"), (502, False, "command_timeout"))


@unittest.skipUnless(office.NODE, "node 필요")
class Screen(unittest.TestCase):
    js = office.Office.js

    def test_late_queue_reply(self):
        self.js(office.CHAT + office.section("function setPanelStatus(", "// ---------- D6") +
                office.section("async function talkSend(", "talkInput.addEventListener") + """
const talkInput=el('t-input'), talkStatus=el('t-status');
talkKey=key;
const timers=new Map();
function setTimeout(fn,ms){ timers.set(fn,ms); return fn; }
function clearTimeout(fn){ timers.delete(fn); }
fetch=async (url,opts)=>{
  sent.push(JSON.parse(opts.body).text);  // QUEUED, 응답만 31초 뒤
  return {json:()=>new Promise(resolve=>setTimeout(()=>resolve({ok:true}),31000))};
};
const area=el('p-text');
for (const [field,send,status] of [
  [input,()=>enter(input),null], [area,()=>el('p-send').onclick(),el('p-status')],
  [talkInput,talkSend,talkStatus]]){
  field.value='  원문  '; const done=send(); await flush();
  assert.deepEqual([...timers.values()],[30000,31000]);
  for (const [fn,ms] of [...timers]) if (ms===30000) fn();
  await done;
  const msg=status ? status.textContent : chats.at(-1)[2];
  assert.match(msg,/접수 여부 미확인.*좌석.*확인.*다시/);
  assert.doesNotMatch(msg,/(전달|전송) 실패/);
  assert.equal(field.value,'  원문  ');
  for (const fn of timers.keys()) fn();
  timers.clear(); await flush();
}
assert.deepEqual(sent,['원문','원문','원문']);
assert.equal(pendingCmd,null);
""")


def low_memory(folder):
    script = Path(folder, "cys-dept")
    script.write_bytes(Path(progress.DEPT).read_bytes())
    script.chmod(0o700)
    Path(folder, "javis_resource_gate.py").write_text(
        'def new_dept_memory(): return dict(level="hard", value=100, hard=256)\n', encoding="utf-8")
    return script


class Memory(requests.Base):
    def test_late_refusal(self):
        rid = self.proposed_confirmed()  # 부모 게이트 allow, 자식만 100MiB
        low_memory(self.fbin)
        Path(self.fbin, "cys").write_text("#!/bin/sh\nexit 1\n")
        self.assertEqual(self.tick(), 0)
        r = self.req(rid)
        self.assertIn("100MiB", Path(self.m.root_dir(), ".create-%s.log" % r["key"]).read_text())
        self.assertEqual(self.reg(), {})
        say = self.run_cmd("status", "--say", rid)[1]["say"]
        for left in ("카탈로그", "맡은 일 파일", "CLAUDE.md"):
            self.assertIn(left, say)
        self.assertEqual(r["fail_reason"], "resource", say)
        self.assertRegex(say, "지우기.*다시")
        self.assertNotIn("create_rc", say)


class CRLF(unittest.TestCase):
    def setUp(self):
        self.sb = sb = progress.Sandbox(CYS_NO_AUTOSTART="1")
        self.addCleanup(sb.cleanup)
        sb.seed_catalog("k", "m")
        script = low_memory(sb.tmp)
        # 실제 예약 코드가 장부를 기록한 뒤 내보내는 한 줄만 CRLF 로 바꾼다.
        progress._write_exec(os.path.join(sb.home, ".local", "bin", "python3"), r"""#!/bin/bash
if [[ "$2" == "$CYS_DEPTS_JSON" && $# -ge 6 ]]; then
  line=$("@PY@" "$@") || exit $?
  printf '%s\r\n' "$line"
else
  exec "@PY@" "$@"
fi
""".replace("@PY@", sys.executable))
        ctx = patch.object(progress, "DEPT", str(script))
        ctx.start()
        self.addCleanup(ctx.stop)

    def test_new(self):
        for args in (("create", "k"), ("allocate",)):
            with self.subTest(args=args):
                rc, _, err = self.sb.run(*args, timeout=15)
                self.assertEqual(rc, 8, err)
                self.assertIn("100MiB", err)
                self.assertEqual(self.sb.read_reg(), {})

    def test_reuse(self):
        spec = good_spec()
        self.sb.seed_entry("dept-1", "m", age=0)
        reg = self.sb.read_reg()
        reg["dept-1"]["team_proposal_id"] = spec["id"]
        self.sb.write_reg(reg)
        for args in (("create", "k"), ("allocate", "--team-spec-b64", spec_b64(spec))):
            with self.subTest(args=args):
                rc, out, err = self.sb.run(*args, timeout=15)
                self.assertEqual((rc, out.strip()), (0, "dept-1"), err)
                self.assertEqual(self.sb.read_reg(), reg)


if __name__ == "__main__":
    unittest.main()
