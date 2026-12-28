#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_counsel_doctor_timeout.py — 상담소 daily 의 doctor 칸이 윈에서 60초 상한에 잘리지 않는가 + 시간 초과 때 자손째 끝내는가
(1.1.21 · TICKET=cysr-1121-pack · TODO 76 · 분석 reports/user-reports/2026-11-27-anomaly-analysis.md §10).

★왜: 윈 daily 에서 doctor 칸이 빠진 328건 중 300건이 수집~도착 60초 이상(중앙 63.2초 · 실림 77/404) — javis_counsel.py
  DOCTOR_TIMEOUT_S = 60 에 걸렸다. 고침 = 윈 상한 DOCTOR_TIMEOUT_NT_S(doctor_timeout_s()) + 시간 초과 때 _kill_group 재사용(_run_tree).
세 칸:
  ① 고르기·예산 — 윈 꼴(counsel 모듈의 os 만 name="nt")이면 윈 상한 · 윈 상한 > 70초 · 틱 예산 불변식(최악 합 ≤ 500 − agora 최소 30)
  ② 가짜 cys 가 70초 뒤 doctor JSON 을 내면 윈 상한으로 칸이 실린다(옛 60초면 None)
  ③ 상한 안에 안 끝나면 None 이고, 가짜 cys 가 띄운 손자 프로세스까지 끝난다(옛 subprocess.run 이면 손자가 남는다)
★되돌리면 붉음(2026-11-27 실측 · 변이 4): 윈 상한 60 · probe_doctor 가 DOCTOR_TIMEOUT_S 직접 사용 · probe_doctor 가 옛 _run 사용 ·
  _run_tree 에서 _kill_group 빼고 proc.kill() 만.
  ④(1.1.22 integ3 3g) 윈 꼴에서 데몬 기동 30초 = 그 판 일일 측정 미룸 · 700초·기동 파일 없음/깨짐/미래 = 잰다(fail-open) · 맥·리눅스 무변.
  ⑤(1.1.22 integ4 · codex r6 BLOCK) 5분마다 재기동(매 판 uptime 30초)이어도 그날 첫 미룸 + 60분이면 잰다 · 날 바뀜 = 초기화 ·
    상태 깨짐·첫 시각 미래·쓰기 실패 = 잰다 · 맥·리눅스 = 상태 파일 0. 뮤턴트(상한 제거) = 붉음.
  ⑥(1.1.24 T-D) doctor 에 봉인 대조 상한을 env 로 싣는다 = 바깥 상한 − 나머지 항목 몫 · 이름은 cys.rs 상수와 같다 · 나머지 env 는 그대로.
★소요 ≈75초(② 가 실제로 70초 기다린다 — 60초 경계를 넘는 것이 재는 대상이라 줄일 수 없다).
"""
import json
import os
import signal
import stat
import subprocess
import sys
import tempfile
import time
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
sys.dont_write_bytecode = True

import javis_counsel as jc  # noqa: E402

NOWIN = {"creationflags": 0x08000000} if os.name == "nt" else {}

DOCTOR_JSON = {"fix": False, "summary": {"ok": 3, "warn": 1, "fail": 1, "skip": 0},
               "items": [{"name": "hook", "status": "WARN", "detail": "", "action": ""},
                         {"name": "runtime-seal", "status": "FAIL", "detail": "", "action": ""}]}


class _OsNtShape:
    """counsel 모듈의 os 만 윈 꼴로(전역 os.name 무변경)."""
    name = "nt"

    def __getattr__(self, k):
        return getattr(os, k)


def _fake_cys(d, doctor_sleep, grandchild_pidfile=None):
    """가짜 cys — `doctor --json` 이면 (손자를 띄우고) doctor_sleep 초 뒤 JSON. 그 밖 동사 = rc 0 빈 출력."""
    body = [
        "import json, subprocess, sys, time",
        "a = sys.argv[1:]",
        "if a[:2] == ['doctor', '--json']:",
    ]
    if grandchild_pidfile:
        body += [
            "    g = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(120)'],",
            "                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)",
            "    open(%r, 'w').write(str(g.pid))" % grandchild_pidfile,
        ]
    body += [
        "    time.sleep(%r)" % float(doctor_sleep),
        "    print(json.dumps(%r))" % (DOCTOR_JSON,),
        "sys.exit(0)",
    ]
    if os.name == "nt":                     # 윈 = .cmd 감싸개(가짜 cys 가 python 스크립트라)
        py = os.path.join(d, "fakecys.py")
        with open(py, "w", encoding="utf-8") as f:
            f.write("\n".join(body) + "\n")
        exe = os.path.join(d, "cys.cmd")
        with open(exe, "w", encoding="utf-8") as f:
            f.write('@"%s" "%s" %%*\r\n' % (sys.executable, py))
        return exe
    exe = os.path.join(d, "cys")
    with open(exe, "w", encoding="utf-8") as f:
        f.write("#!%s\n" % sys.executable + "\n".join(body) + "\n")
    os.chmod(exe, os.stat(exe).st_mode | stat.S_IXUSR)
    return exe


def _alive(pid):
    if os.name == "nt":
        r = subprocess.run(["tasklist", "/FI", "PID eq %d" % pid, "/NH"], stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=30, **NOWIN)
        return str(pid) in r.stdout.decode("utf-8", "replace")
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    # 좀비(끝났으나 아직 회수 전)는 산 것이 아니다 — ps 상태로 가른다.
    r = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], stdin=subprocess.DEVNULL, capture_output=True, timeout=10)
    st = r.stdout.decode("utf-8", "replace").strip()
    return bool(st) and not st.startswith("Z")


def _cleanup(pid):
    if pid and _alive(pid):
        try:
            if os.name == "nt":
                subprocess.run(["taskkill", "/F", "/PID", str(pid)], stdin=subprocess.DEVNULL,
                               capture_output=True, timeout=30, **NOWIN)
            else:
                os.kill(pid, signal.SIGKILL)
        except (OSError, subprocess.SubprocessError):
            pass


def main():
    fails = []

    # ① 고르기 · 예산
    with mock.patch.object(jc, "os", _OsNtShape()):
        if jc.doctor_timeout_s() != jc.DOCTOR_TIMEOUT_NT_S:
            fails.append("윈 꼴인데 doctor_timeout_s()=%r ≠ DOCTOR_TIMEOUT_NT_S" % jc.doctor_timeout_s())
    if os.name != "nt" and jc.doctor_timeout_s() != jc.DOCTOR_TIMEOUT_S:
        fails.append("맥·리눅스 상한이 바뀜: %r" % jc.doctor_timeout_s())
    if not jc.DOCTOR_TIMEOUT_NT_S > 70:
        fails.append("윈 상한 %r ≤ 70초 — 60초에서 잘리던 기기(중앙 63.2초)를 못 덮는다" % jc.DOCTOR_TIMEOUT_NT_S)
    # 틱 예산: 한 판(TICK_CAP_S 540 = cysd command 잡 600초 안쪽) 안에서 최악 합이 넘치면 안 된다.
    #   (1.1.22 cysr-1122-agora-path-1202) 아고라 길(ensure_client 잠금 60 · agora 몫 ≥30)이 빠지고 신호 줄 잠금 2번(미룬 지우기 · 정리)이 들어왔다.
    worst_facts = (2 * jc.LOCK_WAIT_S + 2 * jc.CLI_TIMEOUT_S + jc.DOCTOR_TIMEOUT_NT_S + jc.KILL_BUDGET_S
                   + 2 * jc.HELP_TIMEOUT_S)
    room = jc.TICK_CAP_S
    if worst_facts > room:
        fails.append("틱 예산 초과: 최악 %.0f > %d" % (worst_facts, room))

    tmp = tempfile.mkdtemp(prefix="counsel-doctor-")

    # ② 70초 걸리는 doctor — 윈 상한이면 실린다
    exe = _fake_cys(os.path.join(tmp), 70)
    with mock.patch.dict(os.environ, {"CYS_CYS_BIN": exe}), \
            mock.patch.object(jc, "doctor_timeout_s", lambda: jc.DOCTOR_TIMEOUT_NT_S):
        t = time.monotonic()
        got = jc.probe_doctor()
        took = time.monotonic() - t
    want = {"ok": 3, "warn": 1, "fail": 1, "skip": 0, "warn_ids": ["hook"], "fail_ids": ["runtime-seal"]}
    if got != want:
        fails.append("70초 doctor 가 윈 상한에서 안 실림(%.1f초 · got=%r)" % (took, got))

    # ③ 상한 안에 안 끝나면 None · 손자까지 끝남
    d3 = os.path.join(tmp, "kill")
    os.makedirs(d3)
    pidfile = os.path.join(d3, "grandchild.pid")
    exe3 = _fake_cys(d3, 60, grandchild_pidfile=pidfile)
    gpid = None
    try:
        with mock.patch.dict(os.environ, {"CYS_CYS_BIN": exe3}), \
                mock.patch.object(jc, "doctor_timeout_s", lambda: 3):
            t = time.monotonic()
            got3 = jc.probe_doctor()
            took3 = time.monotonic() - t
        if got3 is not None:
            fails.append("상한(3초) 넘긴 doctor 가 None 이 아님: %r" % (got3,))
        if took3 > 3 + jc.KILL_BUDGET_S:
            fails.append("시간 초과 뒤 회수가 끝내기 몫을 넘김(%.1f초)" % took3)
        try:
            gpid = int(open(pidfile).read().strip())
        except (OSError, ValueError):
            fails.append("가짜 cys 가 손자 pid 를 못 남김 — ③ 이 공허함")
        if gpid:
            deadline = time.monotonic() + 5
            while _alive(gpid) and time.monotonic() < deadline:
                time.sleep(0.2)
            if _alive(gpid):
                fails.append("시간 초과 뒤 손자 프로세스(pid %d)가 살아 있음 — 자손째 끝내기 실패" % gpid)
    finally:
        _cleanup(gpid)

    # ④(1.1.22 integ3 3g) 윈 = 데몬 기동 10분 안이면 그 판의 일일 측정을 미룸 · 읽기 실패·미래 시각 = 종전대로(fail-open) · 맥·리눅스 무변.
    #   _daily_due 의 앞 조건(켬·갱신기 id·그날 미완)은 참으로 고정하고 기동 시각(delivery-base.epoch.json started)만 바꾼다.
    sd = os.path.join(tmp, "state4")
    os.makedirs(sd)
    ef = os.path.join(sd, "delivery-base.epoch.json")
    import datetime as _dt

    def put_started(age_s):
        if age_s is None:
            if os.path.exists(ef):
                os.remove(ef)
            return
        with open(ef, "w", encoding="utf-8") as f:
            if age_s == "garbage":
                f.write("{not json")
            else:
                t = _dt.datetime.now(_dt.timezone.utc) - _dt.timedelta(seconds=age_s)
                f.write(json.dumps({"started": t.strftime("%Y-%m-%dT%H:%M:%SZ")}))
    cases = (("윈 · 기동 30초", True, 30, False), ("윈 · 기동 700초", True, 700, True), ("윈 · 기동 파일 없음", True, None, True),
             ("윈 · 기동 파일 깨짐", True, "garbage", True), ("윈 · 기동 시각 미래(시계)", True, -3600, True),
             ("맥·리눅스 · 기동 30초", False, 30, True))
    got4 = []
    with mock.patch.dict(os.environ, {"CYS_STATE_DIR": sd}), \
            mock.patch.object(jc, "auto_enabled", lambda cfg: True), \
            mock.patch.object(jc, "read_install_id", lambda: "iid-test"), \
            mock.patch.object(jc, "_read_help_state", lambda cfg: {}), \
            mock.patch.object(jc, "_facts_of_day", lambda cfg, day: None):
        for lab, nt, age, want in cases:
            put_started(age)
            if nt:
                with mock.patch.object(jc, "os", _OsNtShape()):
                    due = jc._daily_due(os.path.join(tmp, "cfg4"))
            else:
                due = jc._daily_due(os.path.join(tmp, "cfg4"))
            got4.append((lab, due))
            if due is not want:
                fails.append("3g %s: _daily_due=%r (기대 %r)" % (lab, due, want))
    if jc.DAILY_WARMUP_NT_S < 300:
        fails.append("3g 윈 미룸 %r초 — 기동 부하(30~40초 뒤 daily)를 피하기에 짧음" % jc.DAILY_WARMUP_NT_S)

    # ⑤(1.1.22 integ4 · codex r6 BLOCK) 미룸은 유한하다 — 데몬이 계속 다시 떠 매 판 uptime 30초여도 그날 첫 미룸 + 60분이면 잰다 ·
    #   날이 바뀌면 처음부터 · 상태 읽기·쓰기 실패 = 잰다 · 맥·리눅스 = 상태 파일도 안 만든다.
    #   판 시각(now)을 흉내 내고 기동 시각을 매 판 「그 판 − 30초」로 다시 적는다(5분마다 재기동 + 판).
    def put_started_at(t):
        with open(ef, "w", encoding="utf-8") as f:
            f.write(json.dumps({"started": (t - _dt.timedelta(seconds=30)).strftime("%Y-%m-%dT%H:%M:%SZ")}))
    T0 = _dt.datetime(2026, 12, 4, 3, 0, 0, tzinfo=_dt.timezone.utc)    # KST 12:00 = 그날 안
    cap_m = jc.DAILY_WARMUP_CAP_S // 60
    got5 = []
    with mock.patch.dict(os.environ, {"CYS_STATE_DIR": sd}), \
            mock.patch.object(jc, "auto_enabled", lambda cfg: True), \
            mock.patch.object(jc, "read_install_id", lambda: "iid-test"), \
            mock.patch.object(jc, "_read_help_state", lambda cfg: {}), \
            mock.patch.object(jc, "_facts_of_day", lambda cfg, day: None):

        def due_at(cfg, t, nt=True):
            put_started_at(t)
            if nt:
                with mock.patch.object(jc, "os", _OsNtShape()):
                    return jc._daily_due(cfg, t)
            return jc._daily_due(cfg, t)

        cfg5 = os.path.join(tmp, "cfg5")
        for day_off in (0, 1):                                            # 그날 · 다음 날(초기화)
            for m in range(0, cap_m + 10, 5):
                t = T0 + _dt.timedelta(days=day_off, minutes=m)
                due = due_at(cfg5, t)
                want = m >= cap_m
                got5.append((day_off, m, due))
                if due is not want:
                    fails.append("integ4 반복 재기동 %d일째 +%d분: _daily_due=%r (기대 %r)" % (day_off, m, due, want))
        st5 = os.path.join(cfg5, jc.COUNSEL_DIR, jc.DAILY_WARMUP_STATE)
        with open(st5, "w", encoding="utf-8") as f:                       # 상태 깨짐 = 잰다
            f.write("{not json")
        if due_at(cfg5, T0 + _dt.timedelta(days=2)) is not True:
            fails.append("integ4 상태 파일 깨짐인데 미룸(fail-open 아님)")
        with open(st5, "w", encoding="utf-8") as f:                       # 첫 시각이 미래(시계 되돌림) = 잰다
            f.write(json.dumps({"day": jc.counsel_day(T0 + _dt.timedelta(days=3)), "first": (T0 + _dt.timedelta(days=4)).timestamp()}))
        if due_at(cfg5, T0 + _dt.timedelta(days=3)) is not True:
            fails.append("integ4 첫 미룸 시각이 미래인데 미룸")
        blocker = os.path.join(tmp, "cfg5-file")                          # 상태 쓰기 실패(설정 자리가 파일) = 잰다
        with open(blocker, "w") as f:
            f.write("x")
        if due_at(blocker, T0) is not True:
            fails.append("integ4 상태 쓰기 실패인데 미룸(fail-open 아님)")
        cfg5m = os.path.join(tmp, "cfg5-mac")
        if os.name != "nt" and due_at(cfg5m, T0, nt=False) is not True or os.path.exists(os.path.join(cfg5m, jc.COUNSEL_DIR, jc.DAILY_WARMUP_STATE)):
            fails.append("integ4 맥·리눅스 = 잼 · 상태 파일 0 이 아님")
    if jc.DAILY_WARMUP_CAP_S > 3 * 3600:
        fails.append("integ4 미룸 상한 %r초 — 그날 측정이 너무 늦음" % jc.DAILY_WARMUP_CAP_S)

    # ⑥(1.1.24 · TICKET=cysr-1124-close-1222 · T-D) 봉인 대조 상한 — 안쪽 < 바깥쪽이라야 느린 기기에서 그 항목만 빠지고 나머지가 실린다.
    d6 = os.path.join(tmp, "sealcap")
    os.makedirs(d6)
    exe6 = _fake_cys(d6, 0)
    src6 = os.path.join(d6, "fakecys.py") if os.name == "nt" else exe6
    seen6 = os.path.join(d6, "env.json")
    body6 = open(src6, encoding="utf-8").read().replace(
        "import json, subprocess, sys, time\n",
        "import json, os, subprocess, sys, time\n"
        "json.dump({k: os.environ.get(k) for k in (%r, 'CYS_T6_KEEP')}, open(%r, 'w'))\n" % (jc.DOCTOR_SEAL_CAP_ENV, seen6), 1)
    with open(src6, "w", encoding="utf-8") as f:
        f.write(body6)
    got6 = []
    for nt, outer, rest in ((True, jc.DOCTOR_TIMEOUT_NT_S, jc.DOCTOR_REST_NT_S), (False, jc.DOCTOR_TIMEOUT_S, jc.DOCTOR_REST_S)):
        if not 0 < rest < outer:
            fails.append("⑥ 나머지 몫 %r 이 바깥 상한 %r 안이 아님" % (rest, outer))
        with mock.patch.dict(os.environ, {"CYS_CYS_BIN": exe6, "CYS_T6_KEEP": "1"}), \
                mock.patch.object(jc, "doctor_timeout_s", lambda: outer), \
                mock.patch.object(jc, "doctor_seal_cap_s", lambda: outer - rest):
            jc.probe_doctor()
        try:
            env6 = json.load(open(seen6, encoding="utf-8"))
        except (OSError, ValueError) as e:
            env6 = {"오류": str(e)}
        got6.append(env6.get(jc.DOCTOR_SEAL_CAP_ENV))
        if env6 != {jc.DOCTOR_SEAL_CAP_ENV: str(outer - rest), "CYS_T6_KEEP": "1"}:
            fails.append("⑥ doctor 가 받은 env %r (기대 상한 %d · 나머지 env 유지)" % (env6, outer - rest))
    here_nt = os.name == "nt"
    if jc.doctor_seal_cap_s() != jc.doctor_timeout_s() - (jc.DOCTOR_REST_NT_S if here_nt else jc.DOCTOR_REST_S):
        fails.append("⑥ doctor_seal_cap_s()=%r" % jc.doctor_seal_cap_s())
    if not here_nt:
        with mock.patch.object(jc, "os", _OsNtShape()):
            if jc.doctor_seal_cap_s() != jc.DOCTOR_TIMEOUT_NT_S - jc.DOCTOR_REST_NT_S:
                fails.append("⑥ 윈 꼴 doctor_seal_cap_s()=%r" % jc.doctor_seal_cap_s())
    rs = os.path.join(HERE, "..", "..", "..", "src", "bin", "cys.rs")      # 설치본 팩에는 없다 — 저장소에서만 대조
    if os.path.isfile(rs) and 'ENV_DOCTOR_SEAL_CAP: &str = "%s"' % jc.DOCTOR_SEAL_CAP_ENV not in open(rs, encoding="utf-8").read():
        fails.append("⑥ env 이름이 cys.rs ENV_DOCTOR_SEAL_CAP 과 다름")

    if fails:
        print("FAIL: " + " | ".join(fails))
        return 1
    print("PASS: 윈 doctor 상한 %d초 — 70초 doctor 실림(%.1f초) · 상한 넘김 None + 손자 끝남(%.1f초) · 틱 예산 최악 %.0f ≤ %d"
          " · 3g 기동 직후 미룸 %s · integ4 반복 재기동 %d판 = 첫 미룸 + %d분에 잼(날 바뀜 초기화 · 깨짐·미래·쓰기 실패 = 잼 · 맥 무변) · 봉인 대조 상한 %s"
          % (jc.DOCTOR_TIMEOUT_NT_S, took, took3, worst_facts, room, got4, len(got5), jc.DAILY_WARMUP_CAP_S // 60, got6))
    return 0


if __name__ == "__main__":
    sys.exit(main())
