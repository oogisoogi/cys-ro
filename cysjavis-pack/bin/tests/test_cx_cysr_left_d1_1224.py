#!/usr/bin/env python3
"""TICKET=cx-cysr-left-d1-1224 — 못 읽은 장부·설정 보존. 임시 홈과 명령 대역만 쓴다."""
import json
import os
import sys
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
from test_cx_cysr_boot_1224 import Scratch, boot, node, owner, pf


class Dept(Scratch):
    def test_registry_bom(self):
        path = self.root / "depts.json"
        doc = {"depts": {"dept-1": {"socket": "test.sock", "cwd": str(self.root)}}}
        path.write_text(json.dumps(doc), encoding="utf-8-sig")
        before = path.read_bytes()
        os.environ["CYS_DEPTS_JSON"] = str(path)
        self.assertEqual(node.dept_registry_cwd("test.sock"), str(self.root))
        with patch.object(node, "open", side_effect=PermissionError):
            self.assertIsNone(node.dept_registry_cwd("test.sock"))
        self.assertEqual(path.read_bytes(), before)

    def setUp(self):
        super().setUp()
        self.path = self.root / "dept-fallback-map.json"
        (self.root / "bin").mkdir()
        for name in ("cys-dept", "javis_bootstrap.py"):
            (self.root / "bin" / name).touch()
        os.environ.update(CYS_SURFACE_ID="7", CYS_DECL_ORIGIN="hook-human", CYS_DEPT_FALLBACK="1")

    def fallback(self):
        def run(cmd, env, timeout):
            if "sock" in cmd:
                return 0, "test.sock", ""
            if cmd[-1] == "allocate":
                return 0, "dept-2", ""
            return 0, "test.sock\n%s" % self.root, ""

        log = Mock()
        with patch.object(boot.os, "name", "posix"), patch.multiple(
                boot, PACK=str(self.root), _DEPT_FB_MAP=str(self.path), _progress=Mock(),
                _is_base_socket=Mock(return_value=True), _base_live_master=Mock(return_value=(True, "ok")),
                _peek_dept_ticket=Mock(return_value=(True,)), _dept_master_alive=Mock(return_value=None)), \
                patch.object(boot, "_run_env", side_effect=run) as calls:
            boot._dept_fallback(log, "")
        return calls, log

    def test_map_bom_reuses_and_keeps_other(self):
        old = {"7": {"dept": "dept-1"}, "8": {"dept": "dept-8"}}
        self.path.write_text(json.dumps(old), encoding="utf-8-sig")
        calls, _ = self.fallback()
        self.assertEqual(json.loads(self.path.read_bytes()).get("8"), old["8"])
        self.assertEqual(calls.call_args_list[0][0][0][-2:], ["sock", "dept-1"])

    def test_map_broken(self):
        # 깨진 내용은 옆에 남기고 새 부서를 만든다. 못 치우면 덮지 않고 보류한다.
        for raw in (b'{"8":', b'[]', b'\xff'):
            with self.subTest(raw=raw):
                self.path.write_bytes(raw)
                with patch.object(boot.os, "replace", side_effect=PermissionError):
                    calls, log = self.fallback()
                self.assertEqual(self.path.read_bytes(), raw)
                calls.assert_not_called()
                self.assertEqual(log.fail.call_args[1]["state"], "dept_fallback_failed")
                self.fallback()
                self.assertEqual(json.loads(self.path.read_bytes())["7"]["dept"], "dept-2")
                self.assertIn(raw, [p.read_bytes() for p in self.root.glob(self.path.name + ".broken-*")])

    def test_map_denied(self):
        self.path.write_bytes(b'{"8":{"dept":"dept-8"}}')
        before = self.path.read_bytes()
        with patch.object(boot, "open", side_effect=PermissionError):
            calls, _ = self.fallback()
        self.assertEqual(self.path.read_bytes(), before)
        calls.assert_not_called()

    def test_map_missing_and_disabled(self):
        os.environ["CYS_DEPT_FALLBACK"] = "off"
        self.fallback()[0].assert_not_called()
        self.assertFalse(self.path.exists())
        os.environ["CYS_DEPT_FALLBACK"] = "1"
        with patch.object(boot.os, "name", "nt"), patch.object(boot, "_dept_fb_load_map") as read:
            self.assertIsNone(boot._dept_fallback(Mock(), ""))
            read.assert_not_called()
        with patch.object(boot, "_lock", None):
            self.fallback()
        self.assertEqual(json.loads(self.path.read_bytes())["7"]["dept"], "dept-2")


class Owner(Scratch):
    def test_config_keeps_each_original(self):
        path = Path(owner._config_path())
        originals = [b'{"selfcheck":false,', b'\xef\xbb\xbf{\r\n"bad":\xff']
        for raw in originals:
            path.write_bytes(raw)
            owner.update_config({"notify_channel": "off"})
            self.assertEqual(owner.config()["notify_channel"], "off")
        self.assertCountEqual([p.read_bytes() for p in self.root.glob("config.json.broken-*")], originals)

    def test_carry_settle(self):
        path = Path(owner._carry_path())
        for raw in (b'{"items":[{"k":"saved"},', b'[]'):
            with self.subTest(raw=raw):
                path.write_bytes(raw)
                owner.settle_turn({"owner": True, "prompt_excerpt": "다음"})
                self.assertIn(raw, [p.read_bytes() for p in path.parent.glob(path.name + ".broken-*")])
                self.assertEqual(owner._load_carry(), [{"k": "second", "text": "다음"}])

    def test_carry_empty_settlement(self):
        owner.update_config({"selfcheck": False})
        path = Path(owner._carry_path())
        path.write_bytes(b'{"items":[')
        self.assertEqual(owner._load_carry(), [])
        self.assertFalse(list(path.parent.glob("*.broken-*")))
        owner.settle_turn({"owner": True})
        self.assertFalse(path.exists())
        self.assertEqual([p.read_bytes() for p in path.parent.glob("*.broken-*")], [b'{"items":['])

    def test_backup_failure(self):
        config, carry = Path(owner._config_path()), Path(owner._carry_path())
        for path in (config, carry):
            path.write_bytes(b"{")
        turn = {"owner": True}
        with patch.object(owner.tempfile, "NamedTemporaryFile", side_effect=OSError("full")):
            for fn in (lambda: owner.update_config({"selfcheck": False}), lambda: owner.settle_turn(turn)):
                with self.assertRaises(owner.StateUnreadable):
                    fn()
        self.assertFalse(turn.get("settled"))
        self.assertEqual((config.read_bytes(), carry.read_bytes()), (b"{", b"{"))

    def test_old_owner_files(self):
        Path(owner._config_path()).write_text('{"selfcheck":false}', encoding="utf-8-sig")
        Path(owner._carry_path()).write_text('{"items":[{"k":"saved","text":"앞"}]}', encoding="utf-8-sig")
        with patch.object(owner, "_lock", None):
            owner.update_config({"notify_channel": "off"})
            owner.settle_turn({"owner": True})
        self.assertFalse(owner.config()["selfcheck"])
        self.assertEqual(owner._load_carry(), [{"k": "saved", "text": "앞"}])
        self.assertFalse(list(self.root.rglob("*.broken-*")))


class Preflight(Scratch):
    def test_appbuild_hook_waits_for_the_lock(self):
        """TICKET=cysr1133-c-0101 P12 · 다른 쪽이 잠금을 쥔 동안 C27 이 설정을 덮으면 그쪽의 변경분이 사라진다."""
        path = self.root / "settings.json"
        path.write_bytes(b'{"mine":1}')
        before = path.read_bytes()
        # 윈도우에서는 셸 찾기가 끼므로 명령 글자는 정해 준다(여기서 보는 것은 잠금뿐).
        cmd = patch.object(pf, "_cys_hook_cmd", return_value="sh appbuild-gate.sh")
        cmd.start()
        self.addCleanup(cmd.stop)
        for wire, limit in ((True, pf.WIRE_LOCK_TIMEOUT_S), (False, 10.0)):
            check = pf.Preflight(fix=True, skips=[], wire_only=wire)
            real, waits = pf._settings_lock, []

            def quick(p, timeout):
                waits.append(timeout)
                return real(p, 0.2)
            with real(str(path), 1.0) as held, patch.object(pf, "_settings_lock", quick):
                self.assertEqual(held.status, pf._lock.ACQUIRED)
                self.assertIn("건너뜀", check._register_appbuild_hook(str(path)) or "")
            self.assertEqual((path.read_bytes(), waits), (before, [limit]))
            self.assertFalse(Path(str(path) + ".bak-preflight").exists())
        # 셸이 없는 윈도우에서 우리 훅을 걷는 길도 같은 파일을 쓴다.
        mine = {"hooks": {"PreToolUse": [{"hooks": [{"type": "command", "command": "sh x"}]}]}}
        path.write_text(json.dumps(mine), encoding="utf-8")
        with real(str(path), 1.0), patch.object(pf, "_settings_lock", quick), patch.multiple(
                pf, shell_hooks_supported=Mock(return_value=False), _hook_entry_is_ours=Mock(return_value=True),
                resolve_registration_targets=Mock(return_value=([str(path)], None))):
            check._degrade_shell_hooks([("PreToolUse", "appbuild-gate.sh")])
        self.assertEqual(json.loads(path.read_bytes()), mine)
        path.write_bytes(before)
        # 풀리면 그 줄만 더하고 남의 것은 그대로.
        self.assertIsNone(check._register_appbuild_hook(str(path)))
        after = json.loads(path.read_bytes())
        self.assertEqual((after["mine"], len(after["hooks"]["PreToolUse"])), (1, 1))

    def test_settings_false_negative(self):
        path = self.root / "settings.json"
        path.write_bytes(b'{"old":true}')
        isfile = os.path.isfile
        with patch.object(os.path, "isfile", lambda p: False if p == str(path) else isfile(p)):
            err = pf._settings_rmw(str(path), lambda d: d.update(new=True))
        self.assertIsNone(err)
        self.assertEqual(json.loads(path.read_bytes()), {"old": True, "new": True})
        self.assertEqual((self.root / "settings.json.bak-preflight").read_bytes(), b'{"old":true}')

    def test_missing_and_bad_settings(self):
        path = self.root / "settings.json"
        with patch.object(pf, "_lock", None):
            self.assertIsNone(pf._settings_rmw(str(path), lambda d: d.update(new=True)))
            self.assertEqual(json.loads(path.read_bytes()), {"new": True})
            path.write_bytes(b"{")
            self.assertTrue(pf._settings_rmw(str(path), lambda d: d.update(new=True)))
            self.assertEqual(path.read_bytes(), b"{")

    def test_unreadable_settings(self):
        path = self.root / "settings.json"
        path.write_bytes(b'{"old":true}')
        mutate = Mock(return_value=None)
        with patch.object(pf, "_open_unblocking_ro", side_effect=PermissionError):
            self.assertTrue(pf._settings_rmw(str(path), mutate))
        mutate.assert_not_called()
        self.assertEqual(path.read_bytes(), b'{"old":true}')

    def test_worker_denied(self):
        os.environ.pop("CYS_WORKER_PROFILE_DIR", None)
        default = self.root / ".claude-worker" / ".claude.json"
        default.parent.mkdir()
        default.write_bytes(b"{}")
        master = self.root / ".cys" / "claude" / ".claude.json"
        master.parent.mkdir(parents=True)
        master.write_bytes(b"{}")
        (self.root / ".cys" / "worker-profile-dir").mkdir()  # 읽기 실패
        p = pf.Preflight(True, [])
        with patch.object(pf, "_probe_which", return_value="uvx"), patch.multiple(
                p, _serena_enable_approved=Mock(side_effect=[False, True]), _mcp_registered=Mock(return_value=False),
                _register_mcp=Mock(return_value=None), _serena_reviewer_gap=Mock(return_value=""),
                _serena_governance_gap=Mock(return_value="")), \
                patch.object(p, "_enable_mcp_server", return_value=None) as enable:
            p.c43_serena()
            enable.assert_not_called()
            p.c43_serena()
        self.assertEqual([c[0][0] for c in enable.call_args_list], [str(master)])
        for row in p.results:
            self.assertEqual(row["status"], pf.WARN)
            self.assertIn("worker-profile-dir", row["detail"])

    def test_worker_defaults_and_override(self):
        os.environ.pop("CYS_WORKER_PROFILE_DIR", None)
        self.assertEqual(pf.Preflight._serena_nodes()[1][1], str(self.root / ".claude-worker" / ".claude.json"))
        (self.root / ".cys").mkdir()
        (self.root / ".cys" / "worker-profile-dir").write_text("~/old\n", encoding="utf-8")
        self.assertEqual(pf.Preflight._serena_nodes()[1][1], str(self.root / "old" / ".claude.json"))
        os.environ["CYS_WORKER_PROFILE_DIR"] = str(self.root)
        self.assertEqual(pf.Preflight._serena_nodes()[1][1], str(self.root / ".claude.json"))


if __name__ == "__main__":
    unittest.main()
