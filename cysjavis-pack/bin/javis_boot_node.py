#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
javis_boot_node.py — 결정론 단일 노드 부트 헬퍼 (부트스트랩 시행착오 재발방지)

배경(2026-06-13 실측 부트스트랩 시행착오 · MASTER_DIRECTIVE §0 등재 · codex R1·R2 적대검증 반영):
  F1 typing_guard 콜드스타트 레이스 — `cys launch-agent`는 pane 생성 직후 *즉시* 디렉티브를
     주입한다. 그러나 갓 뜬 CLI 의 시작 애니메이션이 idle_secs=0 을 유지해 데몬 typing_guard 가
     "사람 입력 중"으로 오탐 → 주입 send 차단(CYS_TYPING_GUARD_SECS=0 무효 — 활동기반).
  F2 launch-agent 가 "failed … closed(role 점유 해제)"로 *허위* 실패보고하나 실제 surface 는
     생존·role 점유 → 재기동 시 claim_denied + litter surface.
  F3 orchestra check 의 agent_alive 가 주입실패(메타=None)·노드래퍼면 구조적 false-negative.
  F4 헌법 가드가 cys send 본문의 "*_DIRECTIVE.md"·"soul.md" 패턴을 헌법쓰기로 오탐·차단.
  F5 막힌 privileged-role surface 회수에 kill -9 필요(surface.close self-only).

★상태 계약 3분리(codex R1 핵심 권고) — 절대 섞지 마라:
  surface_occupied : role 을 가진 비종료 surface 존재(cys list).
  process_present  : 그 surface 자손에 *해당 CLI 고유 바이너리* 프로세스 생존(basename 동등 매칭).
  awake_ready      : 노드가 디렉티브를 읽고 각성 = agent_alive OR 'fresh set-status' 만(프로세스 X).
부트 성공의 유일한 계약 = '이번 주입 이후의 fresh set-status ack(age<주입후 경과)'.

★생존 술어 단일화(codex R2 결함2 — cmd_check 와 reclaim 이 같은 상태를 반대로 해석하던 버그):
  node_alive(status, role) = awake_ready OR quiet_but_alive. orchestra 의 READY 보강과 reclaim 의
  '죽음' 판정이 *같은 함수*를 공유한다 → 건강한 quiet 노드를 reclaim 이 죽이는 모순 차단.
  quiet_but_alive = '각성 이력(set-status state 존재) + 현재 surface_ref 에 결박된 pid 의 기대 agent
  프로세스 생존'. status 를 surface_ref 로 결박해 litter/exited row·과거이력 오인(codex R2 결함1·5) 차단.

★★공유 술어 3종 단일 export (T-0147-7 W2 · CS-1② · A1 클래스 소멸):
  이 모듈이 `node_liveness()`·`role_family()` 의 **유일 정의**이고, `javis_orchestra` 가
  `slot_satisfied()` 의 유일 정의다. 전 소비처(orchestra check · bootstrap 결손 · wakeup zombie
  가드 · reclaim · PRE-CHECK)가 **import 소비만** 한다 — 각자 판정을 재구현하면 판정 이원화로
  재발한다(cysd governance.rs:1343-1360 · handlers.rs:1266-1268 가 두 번 문서화한 그 클래스).

  node_liveness(status, role) → (grade, reason)
    "awake_confirmed"  각성 **확정**. 근거는 ①`awakened_at` 래치(데몬 SOT·영속·단방향) 또는
                       ②신선 set-status ack. 재주입·재스폰 금지.
    "alive_presumed"   생존 **추정**. agent_alive 단독 / 좌석 점유(자손 프로세스) / quiet_but_alive.
                       ★agent_alive 단독은 '각성'이 아니다(B6): 빈 CLI 도 프로세스는 산다.
                       그래도 재스폰·재주입은 금지다(있는 노드를 두 번 띄우면 A1 역방향 결함).
    "gate_pending"     ★(U-10) 살아 있으나 **첫기동 관문에 갇힘**(입력 불가). 충족 아님 ·
                       재스폰 아님 · 파괴 아님 — 관측·보고 후 사람 1회 조치. 데몬 wire 키
                       `gate_pending`(null=축 미도입/무신호). 생산자는 U-11/U-13.
    "absent"           좌석 없음/exited/좌석 비었음(자손 0). 스폰 대상.
    "unknown"          **판정 불가**(좌석 프로브 실패). 3등급 중 하나가 아니라 '타입으로 구분되는
                       판정불가'다(CS-2 원칙: 판정과 판정불가는 절대 융합하지 않는다).
                       소비 규약 = Unknown 이원 규칙(아래 resolve_unknown_for_spawn 참조).

  ★래치 단방향 불변식(금지 방향 ⑦ · 비평2 B-1): 래치 **존재**=awake 확정. 래치 **부재**는
    NOT-awake 가 아니다 — 배포 이전에 각성한 노드·데몬 재시작 직후는 영원히 래치가 없다
    (legacy-presumed). 그러므로 부재는 기존 균형 술어(agent_alive OR fresh set-status —
    codex R1/R2 적대검증 산물)로 **강등**만 하고, 어떤 경로도 '래치 없음 ⟹ 재주입/재스폰'을
    유도하지 못한다. 이 불변식이 깨지면 A1 라이브락의 역방향(건강한 전 팀 재스폰)이 신설된다.

프로토콜(idle-then-inject):
  1) PRE-CHECK  awake_ready 면 already_up. 점유만 됐고 미각성이면 입양→주입.
  2) LAUNCH     없을 때만 launch-agent 1회. 실패 텍스트 무시·cys list 재조회(F2).
  3) POLL-IDLE  idle_secs>=IDLE 안착까지 폴링(F1). 폴링 중 awake_ready 잡히면 즉시 종료.
  4) INJECT     주입 직전 t_inject 기록. 자연어(확장자 없음·F4) 각성 지침을 `cys send --queued`
                단일경로로 주입(메시지+자동 Return 원자적·typing_guard 우회·중복 위험 제거 — codex R2 결함4).
  5) VERIFY     t_inject *이후*의 fresh set-status ack(age<경과·+마진 없음 — codex R2 결함3)만 성공.

사용:
  python3 javis_boot_node.py --role cso --agent claude [--cwd D] [--idle 4] [--timeout 90] [--json]
  python3 javis_boot_node.py --reclaim --role cso          # 막힌(죽은) 미각성 surface 결정론 회수
  python3 javis_boot_node.py --self-test                   # 순수함수 회귀 배터리
  종료코드 0=각성확정/회수성공/self-test통과 · 1=미확정(타임아웃) · 2=치명(데몬다운·인자오류).

이 헬퍼는 결정론 환원 원칙(MASTER_DIRECTIVE §12)의 산물 — 노드 기동을 LLM 시행착오가 아니라
스크립트가 처리한다.
"""
import argparse
from functools import partial
import json
import os
import re
import subprocess
import sys
sys.dont_write_bytecode = True  # SEAL-1 층4: 호출자 env 와 무관하게 형제 import 의 __pycache__ 기록 차단(D-pyc 2026-09-21)
import time

# Windows: cysd(콘솔 없음)가 띄운 스케줄 잡의 python 이 콘솔 자식(cys.exe·powershell·python)을
# 그냥 스폰하면 새 콘솔 창이 할당돼 주기마다 창이 깜빡인다(javis_hud_bridge.NOWIN 과 같은 실사고
# 계열 · TICKET=cysr-brand-version). 이 파일의 모든 subprocess 호출에 **NOWIN 을 전개한다. 타 OS 무동작.
NOWIN = {"creationflags": 0x08000000} if os.name == "nt" else {}

# ★로케일 비의존 I/O(W-A4 · 선례 javis_bootstrap.py R3/D-IMPL-3 · javis_detect.py G9): ANSI
#   코드페이지가 UTF-8 이 아닌 Windows(한국어 cp949·서구 cp1252·일본 cp932)에서 stdout 이
#   파이프로 캡처되면 한글 진단·`—` 류 특수문자 출력이 UnicodeEncodeError 로 즉사한다 —
#   실측: PYTHONIOENCODING=cp949 에서 --self-test 의 "self-test OK — …" 가 U+2014 크래시.
#   '기동은 됐는데 보고가 크래시'는 미확정(exit 1)/치명(exit 2) 계약 밖의 파이썬 traceback
#   exit 1 로 접혀 오귀속을 만든다. 출력 인코딩만 고정 — node_liveness·seat_state 등 판정
#   로직 무접촉(W-A4 허용 범위 = 이 블록 추가뿐). try/except 는 reconfigure 부재(구형
#   파이썬·비 TextIOWrapper) 허용 — 형태는 선례와 자구 동일(사본 드리프트 방지).
for _s in (sys.stdout, sys.stderr):
    try:
        _s.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

PACK_DIR = os.environ.get("CYS_PACK_DIR") or os.path.expanduser("~/.cys/pack")
STATUS_FRESH_SECS = 600   # set-status 신선도 임계('살아 일하는 중' 인정 폭)

# ★번들 파이썬(Windows embeddable · python312._pth) 경로 가드 — 형제 모듈 import 보장.
#   ._pth 는 표준 경로 계산을 우회해 **스크립트 폴더를 sys.path 에 넣지 않는다**
#   (2026-07-29 Windows 0.14.4 실측: `ModuleNotFoundError`). unix/mac 은 스크립트 폴더가 이미
#   sys.path[0] 이라 이 블록은 무동작(멱등). append 인 이유는 형제 발견이 목적이고 stdlib
#   precedence 를 강등하지 않기 위함이다(선례: javis_orchestra.py·javis_report.py).
#   ★W2 에서 이 가드가 **필수**가 됐다 — javis_budget 형제 import 가 아래에 생겼고,
#   test_import_guard 가 '형제 import 는 유효 가드 뒤에만' 을 기계 강제한다.
_SELF_DIR = os.path.dirname(os.path.abspath(__file__))
if _SELF_DIR not in sys.path:
    sys.path.append(_SELF_DIR)

# ★시간 예산 단일 소스(B9·B17·P3-A-120S) — 상수 곱 산술 금지. import 실패 시에만 leaf 하한 폴백.
try:
    import javis_budget as _budget
except Exception:                                     # 부서 팩 결손·팩 스큐 — 새 크래시 지점 금지
    _budget = None

# ★각성 보장 루프(TICKET=pack-awaken-enter) — javis_phoenix fresh 경로와 공유하는 단일 구현.
#   import 실패(팩 스큐)는 루프만 건너뛴다 — 종전 부트 흐름은 그대로다.
try:
    import javis_awaken as _awaken
except Exception:
    _awaken = None


def budget(name, fallback):
    """예산 leaf 해소 — javis_budget 가 유일 SOT. 소비 불가 시 명시 폴백(조용한 접힘 금지)."""
    if _budget is None:
        return fallback
    try:
        return _budget.leaf(name)
    except Exception:
        return fallback


# ── 공유 술어: liveness 등급 상수(전 소비처가 문자열 리터럴 대신 이 상수를 쓴다) ──
LIVENESS_AWAKE = "awake_confirmed"
LIVENESS_PRESUMED = "alive_presumed"
# ★(U-10) 좌석 **제4 등급** — 프로세스는 살아 있으나 첫기동 관문(테마 → 로그인방식 → OAuth →
#   폴더신뢰 → 면책 → 새기능안내)에 갇혀 **입력을 받을 수 없는** 좌석. Rust 정본
#   `cys.rs SeatLiveness::GatePending` 의 python 미러이고, wire 키 이름도 같다(`gate_pending`).
#   ★충족(satisfied)이 **아니다**: 살아 있지만 쓸 수 없으므로 팀이 선 것이 아니다.
#   ★재스폰 대상도 **아니다**: pane 도 프로세스도 살아 있다 — 새 좌석을 만들면 claim_denied·
#     litter 만 남고, 기존 pane 에 주입하면 살아 있는 입력창을 파괴한다(치명 앵커 ④).
#     정답은 관측·보고이고 조치는 사람 1회다.
#   ★이 팩에는 **생산자가 없다**(U-10 = additive 착지): 데몬 wire 값이 항상 null 이라 이 등급은
#     도달 불가이고 거동은 종전과 같다. 생산은 U-11/U-13 이 한다.
LIVENESS_GATED = "gate_pending"
LIVENESS_ABSENT = "absent"
LIVENESS_UNKNOWN = "unknown"

# ★(U-10) 롤백 킬스위치 — Rust `cys::ENV_GATE_PENDING` 과 **같은 이름·같은 극성**의 미러.
#   `CYS_GATE_PENDING=0` 이면 이 축을 통째로 무시하고 종전 3등급 판정으로 즉시 복귀한다.
GATE_PENDING_ENV = "CYS_GATE_PENDING"
# ★(BLOCK-3 · 2026-08-24) 마스터 롤백 스위치 — Rust `cys::ENV_BOOT_GATES` 미러.
#   `CYS_BOOT_GATES=0` 하나면 이 캠페인이 추가한 판정 축이 **전부** 종전으로 돌아간다.
#   축 노브를 따로 기억해야 복귀하는 구조는 사고 순간에 사람이 쓸 수 없다는 것이 그 근거다.
BOOT_GATES_ENV = "CYS_BOOT_GATES"
# ★(U-11) 보류 귀결 강등 스위치 — Rust `cys::ENV_GATE_PENDING_CLOSE` 미러.
#   `CYS_GATE_PENDING_CLOSE=1` 이면 보류가 즉시 close 로 강등된다(= 보류 장치가 꺼진 상태).
GATE_PENDING_CLOSE_ENV = "CYS_GATE_PENDING_CLOSE"
# wire 키 이름 정본 — surface.list · org.status · topology.json · Rust `cys::GATE_PENDING_KEY`.
GATE_PENDING_KEY = "gate_pending"
# 좌석 캐시의 유일 writer = cysd watchdog 틱(governance.rs:13,:47 — 5초). Unknown 의 시한부
# 해소는 '1주기 대기'가 상한이다(그 이상 기다리는 것은 가용성 손해이고, 중복 스폰은 boot 락이 막는다).
SEAT_WATCHDOG_TICK_S = 5

# agent → 자식프로세스 comm 고유 바이너리 basename(생존탐침 전용 — 각성/READY 판정엔 안 씀).
# ★범용 "node" 폴백·빈문자 매칭 금지(codex R1 결함2)·substring 금지(codex R2 논쟁점: my-claude-helper
# 오매칭) → basename 동등 매칭. 실측 2026-06-13: claude=claude · codex=codex(node 래퍼 아래 손자)
# · gemini=agy(Antigravity CLI) · grok=grok.
AGENT_COMM = {
    "claude": ("claude",),
    "codex":  ("codex",),
    "gemini": ("agy", "gemini"),
    "grok":   ("grok",),
}
# role → 기대 agent(status 의 agent 메타가 None 일 때 명시 매핑 — wildcard 추정 금지).
ROLE_AGENT = {
    "cso": "claude", "worker": "claude", "master": "claude",
    "reviewer-gemini": "gemini", "reviewer-codex": "codex",
    "reviewer-grok": "grok", "reviewer": "claude",
    # ★무구독 폴백(2026-06-14): agy/codex 미감지 시 Claude 대체 리뷰어 슬롯.
    "reviewer-claude-1": "claude", "reviewer-claude-2": "claude",
}
# role → (각성 지침에서 가리킬 디렉티브 자연어 명칭[확장자 없음 — F4], 기본 set-status state)
ROLE_DIRECTIVE = {
    "master":          ("MASTER(부서장) 절대지침", "working"),
    "cso":             ("CSO(최고 시스템 운영자) 절대지침", "working"),
    "worker":          ("WORKER(워커) 절대지침", "waiting"),
    "reviewer-gemini": ("REVIEWER(리뷰어) 절대지침", "waiting"),
    "reviewer-codex":  ("REVIEWER(리뷰어) 절대지침", "waiting"),
    "reviewer":        ("REVIEWER(리뷰어) 절대지침", "waiting"),
    "reviewer-claude-1": ("REVIEWER(리뷰어) 절대지침", "waiting"),
    "reviewer-claude-2": ("REVIEWER(리뷰어) 절대지침", "waiting"),
}


# ───────────────────────── cys 호출 ─────────────────────────
# ★조각 1: `cys launch-agent --resume-saved` 의 「저장 대화를 지키려고 멈춤」(cys EXIT_RESUME_HELD) — 이 도구도 같은 값으로 끝난다.
EXIT_RESUME_HELD = 93
# ★seatkeep-t1: cys 대화 임대 거절 줄(`· <역할>: 대화 <id> … 띄우지 않음`) — rc 93 이 조각 1 의 「잇지 못함」 과 같은 값이라
#   줄 모양으로 가른다(javis_phoenix `_LEASE_REFUSAL_RE` 와 같은 꼴 · cys session_lease_cli 의 거절 줄).
_LEASE_LINE_RE = re.compile(r"^\s*(?:\[launch-agent\] --resume-saved: )?·?\s*\S+: 대화 \S+ .*띄우지 않음")


def _lease_refusal_line(err):
    for ln in (err or "").splitlines():
        if _LEASE_LINE_RE.search(ln):
            return ln.strip()[:200]
    return None


def run(args, timeout=15):
    try:
        r = subprocess.run(args, stdin=subprocess.DEVNULL, capture_output=True, timeout=timeout, **NOWIN)
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")
    except Exception as e:
        return 255, "", str(e)


def _kill(pid, force=False):
    """OS중립 프로세스 종료(RC-6) — unix=`kill [-9] <pid>`, Windows=`taskkill /PID <pid> /T [/F]`.
    Windows엔 kill.exe가 PATH에 없어(구: FileNotFoundError로 회수 경로 붕괴) taskkill로 분기한다."""
    if os.name == "nt":
        args = ["taskkill", "/PID", str(pid), "/T"] + (["/F"] if force else [])
    else:
        args = ["kill"] + (["-9"] if force else []) + [str(pid)]
    return run(args, timeout=5)


# ★G24(H-WIN-10): 1차 '그레이스풀' 단계가 이 플랫폼에서 **실제로 효과가 있나**.
#   Windows 의 `taskkill /PID <pid> /T`(무 `/F`)는 WM_CLOSE 를 보내는 것이고, 콘솔 프로세스
#   (claude·codex·agy 같은 CLI TUI)는 메시지 루프가 없어 **종료되지 않는다** — "This process
#   can only be terminated forcefully" 를 내며 구조적 no-op 이다. 그럼에도 회수 경로는 1차를
#   보내고 1.5s 를 기다리고 나서 강제 단계로 갔다 — 매 회수마다 무의미한 지연 + '그레이스풀을
#   시도했다'는 **거짓 기록**이 남았다.
#   처방(W2 handoff '인터프리터·후보 확대 금지 — loud no-op 이 정답'과 동형): 대체 시그널
#   (CTRL_BREAK 등)을 새로 **발명하지 않는다**. 무효를 **명시 로그**하고 강제 단계로 직행한다.
GRACEFUL_KILL_SUPPORTED = os.name != "nt"
GRACEFUL_KILL_NOOP_REASON = (
    "Windows: 1차 그레이스풀 단계 무효(taskkill /T 무 /F 는 WM_CLOSE — 콘솔 프로세스 미종료) "
    "→ 생략하고 강제 단계로 직행"
)


def cys_status(runner=None):
    # ★W-B1 ④(W-A4b 후속): `timeout=12` 하드코딩 → 예산 leaf `CYS_STATUS_TIMEOUT_S` 배선.
    #   leaf 하한이 12 라 기본값은 동일하되, 이제 orchestra._cys_status_timeout_s 와 이 사본이
    #   '값이 우연히 같은' 게 아니라 **같은 leaf 를 본다** — leaf 가 움직이면 함께 움직인다
    #   (사본 드리프트 차단). import 실패 시 leaf 하한 12 명시 폴백(budget() 계약).
    rc, out, _ = (runner or run)(["cys", "status", "--json"], timeout=budget("CYS_STATUS_TIMEOUT_S", 12))
    if rc != 0:
        return None
    try:
        return json.loads(out)
    except Exception:
        return None


def cys_list_probe(timeout=12):
    """**(ok, rows)** — `cys list` 의 **명령 성공 여부**와 파싱된 행을 분리해 돌려준다.

    ★왜 갈라야 하는가(R2 codex #1 blocking): `cys_list_rows()` 는 rc≠0 에도 `[]` 를 낸다.
      그래서 소비자는 **"재지 못했다"(rc≠0)** 와 **"재 보니 비어 있다"(rc 0 · 행 0)** 를 구분할
      수 없었다. 주소 게이트가 그 둘을 모두 '미측정'으로 접는 바람에, 좌석 레지스트리가 통째로
      비어 있어도 `check` 가 READY/0 을 냈다 — 게이트가 가장 크게 발화해야 할 상태에서 침묵했다.
      두 사실은 **계급이 다르다**: 전자는 판정 유보(고지 후 통과), 후자는 결손(차단)이다.
      이 파일이 exit 2(판정 불가)를 실패와 가르는 것과 **같은 계급 구분**이다.
    `cys_list_rows()` 는 이 함수의 얇은 래퍼로 남는다 — 기존 소비자 계약(항상 list)은 불변이다."""
    rc, out, _ = run(["cys", "list"], timeout=timeout)
    if rc != 0:
        return False, []
    return True, _parse_cys_list(out)


def cys_list_rows():
    """cys list 의 모든 행을 {surface_ref, role, pid, exited} 로 파싱.
    ★key=value 컬럼을 위치가정 없이 전부 훑는다(codex R1 논쟁점: 컬럼순서 변동 견고화).
    ★계약 불변: **실패도 `[]`** 다. 실패와 빈 결과를 갈라야 하면 `cys_list_probe()` 를 써라."""
    return cys_list_probe()[1]


def _parse_cys_list(out):
    """`cys list` stdout → 행 목록(순수 파싱 · 부작용 0). 표를 두 벌로 읽지 않기 위한 단일 지점."""
    rows = []
    for ln in out.splitlines():
        cols = ln.split("\t")
        if not cols or not cols[0].strip().startswith("surface:"):
            continue
        row = {"surface_ref": cols[0].strip(), "role": None, "pid": None, "exited": None}
        for c in cols[1:]:
            if "=" not in c:
                continue
            k, v = c.split("=", 1)
            k, v = k.strip(), v.strip()
            if k == "role":
                row["role"] = v
            elif k == "pid":
                row["pid"] = int(v) if v.isdigit() else None
            elif k == "exited":
                row["exited"] = (v == "true")
        rows.append(row)
    return rows


def role_surface_row(role):
    """role 을 가진 비종료 surface 1건 반환(없으면 None)."""
    for r in cys_list_rows():
        if r["role"] == role and r["exited"] is False:
            return r
    return None


def status_surface(status, role):
    for s in status.get("surfaces", []):
        if s.get("role") == role and not s.get("exited"):
            return s
    return None


def _pid_for_surface_ref(surface_ref):
    """주어진 surface_ref 의 비종료 row 의 pid(없으면 None). status 를 그 surface 생애에 결박."""
    for r in cys_list_rows():
        if r["surface_ref"] == surface_ref and r["exited"] is False:
            return r["pid"]
    return None


# ─────────────────── 상태 계약 3분리 ───────────────────
# Windows 실행 확장자 화이트리스트(Rust governance.rs WIN_EXEC_EXTS 와 동일 목록·파리티).
# ★임의 확장자 strip 금지 — 목록을 열면 무관 파일이 에이전트로 오판된다.
WIN_EXEC_EXTS = ("cmd", "bat", "exe", "ps1", "com")


def _norm_comm(comm):
    """comm → 비교용 정규명. ①경로 구분자 `/`·`\\` 양쪽으로 basename 추출(Windows 경로는
    posix os.path.basename 이 쪼개지 못한다) ②lower ③등록 실행 확장자 **1개만** 제거.
    ★AGENT_COMM 값 확장이 아니라 입력 정규화로 해결한다 — 원천 명단(정본 바이너리명) 유지."""
    s = (comm or "").strip()
    for sep in ("\\", "/"):
        s = s.rsplit(sep, 1)[-1]
    s = s.lower()
    i = s.rfind(".")
    # i>0: `.cmd` 같은 도트파일(본체가 빈 문자열)은 strip 대상이 아니다.
    if i > 0 and s[i + 1:] in WIN_EXEC_EXTS:
        s = s[:i]
    return s


def _comm_matches(comm, agent):
    """comm(ps -o comm= 결과·macOS 는 전체경로)의 basename 이 agent 고유 바이너리와 동등하면 True.
    ★미지/빈 agent 는 후보 없음→False(wildcard 차단·R1 결함2)·basename 동등(substring 오매칭 차단·R2 논쟁점).
    ★확장자 정규화(2026-07-29 현장 결함 2호 파리티): Windows comm 은 `claude.exe` 로 관측돼
    기본 설정에서도 `("claude",)` 와 불일치→False 였다(잠복 결함). 확장자를 벗겨 성립시킨다.
    단, 개명 래퍼명(`claude-2.cmd`→`claude-2`)은 여기서 여전히 False 다 — 이 함수는 *정본
    바이너리명* 동등 비교이고, 래퍼명 매칭은 cysd 쪽 cmdline_matches_agent 의 책임이다."""
    names = AGENT_COMM.get(agent or "", ())
    if not names:
        return False
    return _norm_comm(comm) in names


def process_present(pid, agent):
    """surface 루트 pid 자손에 agent 고유 프로세스가 살아있으면 True.
    ★recovery/생존추정 보조 전용 — 각성/READY 의 단독 근거로 쓰지 않는다(codex R1 결함1·5)."""
    if not pid or not AGENT_COMM.get(agent or ""):
        return False
    # RC-6: pgrep/ps는 unix 전용 — Windows엔 부재. 이 함수는 보조 생존추정이라(단독 근거 아님)
    # Windows에선 child-scan을 건너뛰고 False로 degrade한다(READY 판정은 화면 marker 등 타 근거 사용).
    if os.name != "posix":
        return False
    seen, frontier = set(), [pid]
    while frontier:
        p = frontier.pop()
        if p in seen:
            continue
        seen.add(p)
        rc, out, _ = run(["pgrep", "-P", str(p)], timeout=5)
        if rc != 0:
            continue
        for c in out.split():
            if not c.isdigit():
                continue
            cpid = int(c)
            _, comm, _ = run(["ps", "-o", "comm=", "-p", str(cpid)], timeout=5)
            if _comm_matches(comm, agent):
                return True
            frontier.append(cpid)
    return False


def awake_ready(status, role):
    """★각성 판정 — awakened_at 래치 OR agent_alive OR fresh set-status(프로세스 제외).
    빈 CLI(디렉티브 미수신)를 각성으로 오인증하지 않는다(codex R1 결함1·5).

    ★W2 B6 — **반전이 아니라 보강**이다(W2 게이트 명문): 래치를 **1순위 확정 근거로 추가**하고,
      기존 균형 술어(agent_alive OR fresh set-status — codex R1/R2 적대검증 산물)는 래치 부재
      기계를 위한 **폴백으로 보존**한다. 여기서 agent_alive 를 빼는 '반전'을 하면 래치 배포 이전
      기계의 건강한 전 팀이 already_up 을 잃고 재입양·재주입 대상이 된다(A1 역방향).
      '각성 확정 vs 생존추정'의 등급 구분은 `node_liveness` 가 담당한다 — 그쪽이 라벨링·결손
      판정의 SOT 이고, 이 함수는 boot_node 프로토콜의 '재기동 생략' 게이트다(층위가 다르다)."""
    s = status_surface(status, role)
    if s is None:
        return False, "surface 없음"
    latch = awakened_latch(status, role)
    if latch is not None:
        # ★W-B1 래치 부정 — node_liveness 와 **같은 3중 AND**(latch_death_confirmed 단일 정의)를
        #   소비한다. 이 게이트가 여기 없으면 boot_node PRE-CHECK 가 죽은 좌석을 already_up 으로
        #   보고해(거짓 성공 exit 0) node_liveness 수리를 우회한다 — 같은 blocker 의 다른 얼굴.
        #   부정 시 즉시 False 인 이유는 node_liveness 의 absent 즉시 반환과 동일(3중 확정은
        #   커널 사실이라 잔여 소프트 신호보다 권위가 높다). 이후 흐름은 비파괴다: 입양→주입
        #   (--queued 는 empty 좌석에 배달 보류) → ack 없으면 injected_unverified(정직한 exit 1).
        dead, dwhy = latch_death_confirmed(s)
        if dead:
            return False, "awakened_at 래치 부정(%s)" % dwhy
        return True, "awakened_at 래치(%d — 각성 확정)" % int(latch)
    if s.get("agent_alive"):
        return True, "agent_alive(래치 부재=legacy-presumed 폴백)"
    st = s.get("status") or {}
    age = st.get("age_secs")
    if isinstance(age, (int, float)) and age <= STATUS_FRESH_SECS and st.get("state"):
        return True, "set-status(%s·age%ss)" % (st.get("state"), int(age))
    return False, "각성신호 없음"


def quiet_but_alive(status, role):
    """각성 이력(set-status state 존재) + 현재 surface_ref 에 결박된 pid 의 기대 agent 프로세스 생존.
    ★프로세스 단독 인증 아님: status.state 가 있어야(=각성 이력) 후보 → 빈 CLI(status 없음) 배제.
    ★status 를 그 surface_ref 의 현재 pid 에 결박해 litter/exited row·과거이력 오인 차단(codex R2 결함1·5).
    주입실패로 agent_alive 가 None 으로 굳은 idle 노드(set-status 노후화)가 살아있음을 인정하는 용도."""
    s = status_surface(status, role)
    if s is None:
        return False
    st = s.get("status") or {}
    if not st.get("state"):           # 각성 이력 없음 → 인증 안 함(빈 CLI 차단)
        return False
    ref = s.get("surface_ref")
    pid = _pid_for_surface_ref(ref) if ref else None
    if not pid:
        return False
    agent = s.get("agent") or ROLE_AGENT.get(role, "")
    return process_present(pid, agent)


def node_alive(status, role):
    """★생존 술어 단일화(codex R2 결함2): orchestra READY 보강과 reclaim '죽음' 판정이 공유.
    awake_ready(각성) OR quiet_but_alive(각성이력+프로세스). 둘 다 아니면 '죽음/미각성'.

    ★W2 이후 이 함수는 `node_liveness` 의 **얇은 래퍼**다(bool 소비처 하위호환) — 등급이 필요한
      소비처는 node_liveness 를 직접 쓴다. unknown 은 여기서 True(=보류측)로 접힌다:
      이 함수의 유일한 파괴 소비처가 reclaim 이고, 파괴 경로의 Unknown 은 무조건 hold 다.

    ★★(U-10 · 치명 앵커 ④) `gate_pending` 도 **True(생존)** 다 — 여기가 이 단위에서 가장
      위험한 한 줄이다. 이 함수의 소비처는 `reclaim`/`_reclaim_verdict` 의 **kill 게이트**이고,
      "충족(satisfied)인가" 와 "살아 있는가(=파괴 금지인가)" 는 **다른 축**이다.
      관문에 갇힌 좌석은 **충족은 아니지만 명백히 살아 있다**(프로세스·pane 존재). 이 등급을
      node_liveness 에 추가하면서 여기 목록에 넣지 않으면, 그 순간 `node_alive` 가 False 로
      뒤집혀 **살아 있는 관문 좌석이 kill 대상**이 된다 — 4종 노드가 모두 첫기동 관문에 갇히는
      신규 프로필에서는 그것이 곧 **전 pane 사망(글자 0)** 이다.
      즉 이 항목은 '새 완화'가 아니라 **종전 안전 계약(살아 있으면 죽이지 않는다)의 보존**이다.
      제거 금지 — 제거하면 U-10 이 스스로 치명위험 ④를 신설한다."""
    grade, _ = node_liveness(status, role)
    return grade in (LIVENESS_AWAKE, LIVENESS_PRESUMED, LIVENESS_GATED, LIVENESS_UNKNOWN)


# ─────────────── 공유 술어 ①: node_liveness (단일 정의 · 전 소비처 import) ───────────────
def awakened_latch(status, role):
    """데몬 SOT 의 `awakened_at` 래치 값(epoch초) — 없으면 None.

    ★단방향(금지 방향 ⑦): 값이 있으면 '주입 후 최소 1회 set-status 를 받았다'는 **확정**이고,
      없으면 **아무것도 말하지 않는다**(구 데몬·업그레이드 전 각성·재시작 직후 = legacy-presumed).
      그래서 이 함수의 None 은 어떤 소비처에서도 'NOT-awake' 로 해석되지 않는다."""
    s = status_surface(status, role)
    if s is None:
        return None
    v = s.get("awakened_at")
    return v if isinstance(v, (int, float)) and v > 0 else None


def seat_state(status, role):
    """좌석(커널 사실) — "occupied"|"empty"|"unknown", 또는 **None=좌석 차원 없음**.

    ★필드 부재(구 데몬·SEAT 도입 이전)와 "unknown"(현 데몬이 프로브 실패를 명시 보고)을
      **절대 융합하지 않는다**. 융합하면 구 데몬에서 전 노드가 영구 unknown → 파괴 경로의
      무조건 hold 규칙과 맞물려 **reclaim 이 영구 마비**된다(회수 불가 = 막힌 좌석 영구화).
      필드 부재는 '이 차원에 대해 아무 말도 없음'이므로 좌석 신호를 쓰지 않고 W2 이전 균형
      술어로 흐르게 한다 — awakened_at 래치의 단방향 규약과 동형(부재 ≠ 부정)."""
    s = status_surface(status, role)
    if s is None:
        return None
    v = s.get("seat")
    if v in ("occupied", "empty", LIVENESS_UNKNOWN):
        return v
    return None


def gate_pending_axis_enabled():
    """★(U-10) 관문 보류 축 노출 판독 — Rust `cys::gate_pending_axis_enabled` 미러.

    계약: **축 노출 ⟺ 보류 장치가 켜져 있다.** 세 스위치 중 **어느 하나**라도 누르면 축이
    통째로 꺼지고 전 소비자가 종전 3등급 판정으로 즉시 복귀한다.
      ① 마스터 `CYS_BOOT_GATES=0` ② 강등 `CYS_GATE_PENDING_CLOSE=1` ③ 축 `CYS_GATE_PENDING=0`

    ★(BLOCK-3 잔여분 · 2026-08-24) 종전엔 ③만 읽었다. Rust 쪽도 같은 결손이라, 마스터를
    눌러도 데몬은 이미 실린 표식을 TTL(30분)까지 계속 직렬화했다 — CLI 는 종전 판정인데
    데몬은 여전히 보류인 **반쪽 롤백**이다. 두 언어가 같은 이름·같은 극성·같은 접기여야
    하고(헬스 검체가 기계 대조한다), 여기서 조건 하나를 고치면 Rust 쪽도 함께 고쳐야 한다.

    극성은 셋 다 **엄격 비교**다(느슨한 truthy/falsy 불가 — 오타 한 글자로 안전장치가 조용히
    뒤집히는 사고 방지). 기본이 '켜짐'인 이유: 잊어서 위험해지는 방향이 아니라 **잊으면 새
    안전장치가 켜져 있는** 방향으로 배치한다."""
    if os.environ.get(BOOT_GATES_ENV) == "0":
        return False
    if os.environ.get(GATE_PENDING_CLOSE_ENV) == "1":
        return False
    return os.environ.get(GATE_PENDING_ENV) != "0"


def gate_pending_info(s):
    """surface row → 관문 보류 근거 dict, 또는 None(무신호).

    ★계약(Rust `cys::gate_pending_from_wire_with` 와 자구 동등): **dict 만** 보류다.
      null·키 부재 = '이 축에 대해 말할 것이 없음'(구 데몬 = 축 미도입)이지 'NOT-gated' 가
      아니다 — 소비자는 그 경우 이 항을 **통째로 생략**하고 종전 판정으로 흐른다
      (awakened_at 래치의 '부재 ≠ 부정' 규약과 동형).
      dict 가 아닌 non-null(스큐·손상)도 **무신호로 접는다**(fail-open → 종전 동작):
      판정불가를 미충족으로 만들면 부트가 영원히 재시도하는 라이브락(A1 클래스)이 된다.
      이 축의 fail-open 방향은 "오늘보다 나빠지지 않는다" 로 고정한다."""
    if not isinstance(s, dict) or not gate_pending_axis_enabled():
        return None
    v = s.get(GATE_PENDING_KEY)
    return v if isinstance(v, dict) else None


def _readiness_budget_s():
    """readiness 최대 예산(초) — 래치 부정 ⓒ항(좌석 나이 가드)의 임계.

    ★Rust 정본과 동일 산식이어야 한다(파리티 계약): cys.rs `budget_readiness_max(0, false)`
      = max(0, BUDGET_READINESS_FLOOR_SECS=30) × BUDGET_READINESS_MULT=2 = 60s.
      python 측 SOT 는 `javis_budget.launch_readiness_max_s()`(같은 산식·같은 leaf —
      cys.rs BUDGET_* 블록과 기계 대조되는 그 leaf 들이다). 여기서 별도 상수를 만들면
      임계가 두 언어에서 갈라져 '한쪽은 기동 중, 한쪽은 죽음 확정'이 된다.
    ★import 실패(부서 팩 결손·팩 스큐) 시 명시 폴백 60.0 — Rust 기본 산식과 동치 값이라
      폴백에서도 파리티가 유지된다(조용한 접힘 금지·예산 모듈 부재가 새 크래시 지점 금지)."""
    if _budget is not None:
        try:
            return float(_budget.launch_readiness_max_s())
        except Exception:
            pass
    return 60.0


def latch_death_confirmed(s, now=None):
    """★래치 부정 3중 AND(W-B1 blocker 수리) — (confirmed, reason). **순수 판정**(부작용 0).

    ★이 계약은 새로 발명한 것이 아니다 — cys.rs `seat_death_confirmed`(파괴적 복구의 유일
      허용 조건·치명위험 ④ 차단 게이트)가 이미 구현한 **정확히 같은 3중 AND** 의 python
      미러다. 두 언어가 같은 좌석을 반대로 판정하면(한쪽은 살았다, 한쪽은 죽었다) 판정
      이원화 결함 클래스(A1·B3)가 재발한다 — 조건 하나라도 여기서 고치면 Rust 쪽도 함께
      고쳐야 한다(tests/test_seat_latch_negation.py 파리티 검체가 기계 대조).

    왜 필요한가(감사 blocker): `awakened_at` 래치는 영속·단방향이라, 한 번 각성한 좌석은
    그 안의 에이전트가 죽어도 영원히 awake_confirmed 로 읽혔다 → 결손 0 → `cys boot` 생략
    → ⑤check 도 같은 술어라 통과 → 죽은 좌석 위에서 "기동 완료" 거짓 성공. 래치를 지우는
    것이 아니라(단방향 불변식 유지 — 금지 방향 ⑦), **죽음이 3중으로 확정된 좌석에서만**
    이번 판정에서 래치를 불신임한다.

    3중 AND — 전부 참일 때만 confirmed(하나라도 불명이면 래치 유지 = 보류 우선):
      ⓐ seat == "empty"          커널 확정 사실(자손 프로세스 0). "unknown"(프로브 실패)·
                                  필드 부재(구 데몬 무신호)는 **절대 트리거 금지** — 판정불가에
                                  래치를 불신임하면 콜드스타트 창(전 좌석 unknown)에서 건강한
                                  전 팀이 결손으로 보인다.
      ⓑ agent_alive is False     **명시적 false 만**. None/키 부재는 '관측 미도달'이다 —
                                  daemon 의 agent_alive 는 3상(true/false/null)이고
                                  (handlers.rs: meta 부재 → null), claim-role 관측 등록이
                                  #[cfg(unix)] 라 **Windows 의 master 좌석은 null 이 영구**다.
                                  낙관적 falsy(`not s.get("agent_alive")`)로 구현하면 Windows
                                  master 래치가 매 check 마다 무효화 → 결손 오판 → node-recover
                                  가 살아있는 claude 입력창에 기동 커맨드 주입 → 치명 앵커 ④
                                  (전 pane 사망). Rust 정본의 `as_bool() != Some(false)` 거부와
                                  자구 동등한 `is False` 로만 통과시킨다.
      ⓒ 좌석 나이 > readiness 예산  방금 만들어진 pane 은 기동 중일 수 있다(create → send →
                                  set_meta → watchdog 관측 사이 창). created_at 미상(부재·0)은
                                  나이를 못 재므로 불신임 금지(Rust `created <= 0.0` 거부 미러).
                                  경계는 엄격 초과(age > floor) — Rust `!(age > floor)` 거부와
                                  동일(age == floor 는 유지측).

    now 인자는 밀폐 테스트용 주입(기본 wall clock) — 판정 로직은 순수함수로 유지한다."""
    seat = s.get("seat")
    if seat != "empty":
        return False, ("seat=%r — 명시적 empty 아님(판정불가·구데몬 무신호에 래치 불신임 금지)"
                       % (seat,))
    if s.get("agent_alive") is not False:
        return False, ("agent_alive=%r — 명시적 false 아님(관측 미도달/meta 부재 — Windows "
                       "master 포함 — 래치 유지)" % (s.get("agent_alive"),))
    created = s.get("created_at")
    if not isinstance(created, (int, float)) or created <= 0:
        return False, "created_at 미상 — 좌석 나이 측정 불가(래치 유지·보류 우선)"
    t = time.time() if now is None else now
    age = t - float(created)
    floor = _readiness_budget_s()
    if not (age > floor):
        return False, ("좌석 나이 %.0fs ≤ readiness 예산 %.0fs — 기동 중일 수 있다"
                       "(레이스 방지·래치 유지)" % (age, floor))
    return True, ("죽음 3중 확정: seat=empty ∧ agent_alive=False ∧ 좌석 나이 %.0fs > "
                  "readiness 예산 %.0fs" % (age, floor))


def node_liveness(status, role):
    """★공유 술어 ① — (grade, reason). 등급 정의·불변식은 모듈 docstring 참조.

    판정 순서가 곧 신호의 권위 순서다:
      ① awakened_at 래치      → awake_confirmed  (데몬 SOT·영속·단방향 · ★래치 부정 3중 AND
                                 이 죽음을 확정한 좌석만 예외로 absent — latch_death_confirmed)
      ② 신선 set-status ack   → awake_confirmed  (부트 성공의 계약)
      ③ gate_pending          → gate_pending     (★U-10: 살아 있으나 관문에 갇힘 — 충족 아님)
      ④ agent_alive 단독      → alive_presumed   (★B6: 각성 아님 — 빈 CLI 도 프로세스는 산다)
      ⑤ 좌석 occupied         → alive_presumed   (커널 사실: 자손 프로세스 존재)
      ⑥ quiet_but_alive       → alive_presumed   (각성이력 + pid 결박 프로세스)
      ⑦ 좌석 unknown          → unknown          (판정 불가 — 이원 규칙 소비)
      ⑧ 그 밖                 → absent           (좌석 없음/exited/좌석 비었음/구 데몬 무신호)

    ★구 데몬(seat 필드 부재)은 ⑦을 건너뛰고 ⑧로 흐른다 — W2 이전 균형 술어와 동일 결론이다
      (부재 ≠ 판정불가. 융합하면 구 데몬에서 reclaim 이 영구 마비된다 — seat_state 주석 참조).

    ★③의 자리가 왜 여기인가(Rust `seat_liveness` 와 **같은 순서**여야 한다 — 파리티):
      · `agent_alive`(④) **앞**: 관문에 갇힌 에이전트도 프로세스는 살아 있다. 뒤에 두면 이
        분기는 영원히 도달 불가(죽은 코드)이고 보류 좌석이 다시 alive_presumed → "이미 가동 중"
        으로 접힌다 — 이 등급의 존재 이유가 사라진다.
      · 래치(①) **뒤**: 래치 단방향 계약(존재 = 각성 확정)은 이 단위에서 건드리지 않는다
        (금지 방향 ⑦). 각성 이력이 있는 좌석의 후발 관문은 **오늘과 같은 결과**(awake_confirmed)
        로 남는다 — 새 사망 경로가 아니고, 그 잔여는 U-11 이 다룬다.
    """
    s = status_surface(status, role)
    if s is None:
        return LIVENESS_ABSENT, "좌석 없음(role 보유 비종료 surface 부재)"
    latch = awakened_latch(status, role)
    if latch is not None:
        # ★W-B1 래치 부정: 래치는 지우지 않는다(단방향 불변식·legacy-presumed 계약 보존).
        #   죽음이 3중 확정(seat=empty ∧ agent_alive is False ∧ 나이>readiness 예산)된 좌석만
        #   이번 판정에서 래치를 불신임하고 absent 로 낸다 — Rust seat_liveness 의 래치 부정과
        #   같은 사실·같은 등급(파리티: Rust 도 부정 후 seat=="empty" 로 흘러 Absent 다).
        #   absent 즉시 반환인 이유: 3중 확정은 커널 사실 기반이라 잔여 소프트 신호(≤600s
        #   신선 set-status = 죽기 직전 마지막 자기보고)보다 권위가 높고, 폴백 순회를 계속하면
        #   그 마지막 자기보고가 최대 10분간 죽은 좌석을 awake 로 되살려 Rust 판정(즉시 Absent)
        #   과 어긋난다(한쪽은 살았다 하고 한쪽은 죽었다 하는 바로 그 결함).
        dead, dwhy = latch_death_confirmed(s)
        if dead:
            return LIVENESS_ABSENT, "awakened_at 래치 부정 — %s" % dwhy
        return LIVENESS_AWAKE, "awakened_at 래치(%d)" % int(latch)
    st = s.get("status") or {}
    age = st.get("age_secs")
    if isinstance(age, (int, float)) and age <= STATUS_FRESH_SECS and st.get("state"):
        return LIVENESS_AWAKE, "set-status(%s·age%ss)" % (st.get("state"), int(age))
    # ★(U-10) ③ 관문 보류 — 프로세스는 살아 있으나 첫기동 관문에 갇혀 **입력 불가**.
    #   반드시 agent_alive 분기 **앞**(위 docstring ③ 사유). 파괴·스폰 어느 것도 유도하지
    #   않는다 — `latch_death_confirmed` 3중 AND(파괴 경로)는 이 등급을 보지 않는다(동결).
    #   ★조각 1: 표식은 에이전트가 죽어도 지워지지 않는다 — 죽음이 3중 확정된 좌석의 표식은 생존 근거가 못 된다(Rust 와 같다).
    gp = gate_pending_info(s)
    if gp is not None and not latch_death_confirmed(s)[0]:
        return LIVENESS_GATED, ("첫기동 관문 보류(gate=%s · 프로세스 생존·입력 불가)"
                                % (gp.get("gate") or "unknown"))
    if s.get("agent_alive"):
        # ★B6: 종전엔 이 신호가 곧 'awake' 였다(self-test 가 그 오답을 박제 중이었다).
        #   프로세스 생존은 '각성'의 증거가 아니다 — 강등해 정직하게 라벨링한다.
        return LIVENESS_PRESUMED, "agent_alive 단독(각성 미확인 — 생존추정·래치 부재=legacy)"
    seat = seat_state(status, role)
    if seat == "occupied":
        return LIVENESS_PRESUMED, "좌석 점유(자손 프로세스 존재·각성 미확인)"
    if quiet_but_alive(status, role):
        return LIVENESS_PRESUMED, "각성이력+pid결박 프로세스 생존(set-status 노후)"
    if seat == LIVENESS_UNKNOWN:
        return LIVENESS_UNKNOWN, "좌석 판정 불가(프로브 실패·구 데몬 필드 부재)"
    return LIVENESS_ABSENT, "좌석 비었음(seat=empty·각성신호 없음)"


def resolve_unknown_for_spawn(role, requery, probe=None, tick_s=None):
    """★Unknown 이원 규칙(비평2 B-2)의 **스폰 경로** 절반 — 시한부 해소.

    파괴 경로(kill·reclaim)의 Unknown 은 무조건 hold 이므로 여기 오지 않는다(fail-closed).
    스폰 경로(boot)의 Unknown 을 영구 hold 하면 GUI 콜드스타트(main.rs:2138 이 앱 시작 즉시
    spawn_orchestra_boot)에서 좌석 캐시가 아직 안 채워진 창에 술어가 구 `!exited` 로 퇴화해
    B3 를 보존한다 — 그래서 **가용성 우선**으로 해소한다:

      워치독 1주기(≤5s) 대기 → 재조회 1회 → 여전히 Unknown 이면 프로브 1회 →
      그래도 불명이면 **결손 취급(스폰)**. 중복 스폰은 boot 락이 방어한다(G11·G12).

    requery() → status(dict|None), probe() → bool|None(프로세스 관측). 둘 다 주입 가능(밀폐 테스트).
    반환: (grade, reason) — grade 는 절대 unknown 이 아니다(시한부 해소의 정의).
    """
    tick = tick_s if tick_s is not None else SEAT_WATCHDOG_TICK_S
    time.sleep(max(0.0, float(tick)))
    st2 = requery()
    if st2 is not None:
        grade, why = node_liveness(st2, role)
        if grade != LIVENESS_UNKNOWN:
            return grade, "워치독 1주기 후 해소 — %s" % why
    if probe is not None:
        try:
            seen = probe()
        except Exception:
            seen = None
        if seen is True:
            return LIVENESS_PRESUMED, "재조회 불명 → 프로브 1회에서 프로세스 관측(생존추정)"
        if seen is False:
            return LIVENESS_ABSENT, "재조회 불명 → 프로브 1회에서 프로세스 부재(결손 취급·스폰)"
    return LIVENESS_ABSENT, ("잔존 불명(워치독 1주기+프로브 1회) → 결손 취급·스폰"
                             " — 중복은 boot 락이 방어")


# ─────────────── 공유 술어 ②: role_family (pack.rs:1674-1684 접두 의미 미러) ───────────────
# ★Rust 정본: `src/pack.rs::role_directive_path` 의 접두 분기(master / worker* / cso* / reviewer*).
#   B10·G26·G2·A3 의 공통 근저는 "같은 역할 가족 판정이 언어마다 재발명됨"이다. 여기가 python 측
#   단일 정의이고, H-PRED-5 가 데몬이 발권 가능한 전 role × 소비처 전수를 기계 대조한다.
#   ★접두 관용의 **경계**: 가족 판정은 '어느 디렉티브를 받는가'(=지침 배선)용이다. 의무 슬롯
#   충족 판정에 쓰면 G26 이 재발한다(reviewer-grok 이 의무 리뷰어 슬롯을 채운 것으로 계상).
#   슬롯 충족은 `javis_orchestra.slot_satisfied` 가, 정확일치 요건은 `role_matches_requirement` 가 담당.
ROLE_FAMILIES = ("master", "worker", "cso", "reviewer")


def role_family(role):
    """role → 가족명("master"|"worker"|"cso"|"reviewer") 또는 None(가족 없음).
    ★master 는 **정확일치**다(pack.rs 와 동일) — 'master-2' 는 가족이 없다(발권되지 않는 이름).
    그 밖은 접두 일치(worker-2·cso-1·reviewer-gemini·reviewer-claude-1 …)."""
    r = (role or "").strip()
    if not r:
        return None
    if r == "master":
        return "master"
    for fam in ("worker", "cso", "reviewer"):
        if r.startswith(fam):
            return fam
    return None


def role_matches_requirement(required, candidate):
    """의무 역할 `required` 가 라이브 역할 `candidate` 로 충족되는가 — **정확일치 + worker 접두만**.

    ★orchestra.cmd_check 의 수용 규약과 byte-equivalent 여야 한다(쌍둥이 규약의 단일화):
      worker 는 데몬이 둘째부터 worker-N 으로 dedup 하므로 접두 수용이 **필수**이고, cso-N·
      reviewer-* 의 관용은 check 에 없으므로 여기에도 없다(G26 의 원인 = 이 관용).
    """
    if required == candidate:
        return True
    if required == "worker":
        return candidate == "worker" or candidate.startswith("worker-")
    return False


def requirement_satisfied(required, live_roles):
    """의무 역할 하나가 라이브 role 집합으로 충족되는가(role_matches_requirement 의 집합판)."""
    return any(role_matches_requirement(required, c) for c in live_roles)


def post_inject_ack(status, role, elapsed, t_inject=None):
    """주입 *이후* 발신된 fresh set-status(=각성 ack)면 True.
    ★age < 주입후 경과시간(엄격·+마진 없음 — codex R2 결함3): 주입 *전* 보고는 age=age0+elapsed>elapsed
    이라 수학적으로 통과 불가. 오직 t_inject 뒤 발신만 통과한다.

    ★W2 B6/B14 추가 근거: `awakened_at` 래치가 t_inject 이후 시각이면 그것도 ack 다(데몬이 첫
      set-status 를 받은 시각을 못박은 값 — age 계산보다 강한 증거다). t_inject 미전달 시엔
      래치 근거를 쓰지 않는다(구 호출부 하위호환 · 과거 래치의 오통과 차단)."""
    s = status_surface(status, role)
    if s is None:
        return False
    if t_inject is not None:
        latch = awakened_latch(status, role)
        if latch is not None and latch >= t_inject:
            return True
    st = s.get("status") or {}
    age = st.get("age_secs")
    return isinstance(age, (int, float)) and bool(st.get("state")) and age < elapsed


# ─────────────── B11: 주입 배달 3분기 (pending / dropped / delivered-무ack) ───────────────
DELIVERY_PENDING = "pending"
DELIVERY_DROPPED = "dropped"
DELIVERY_DELIVERED_NO_ACK = "delivered_no_ack"


def classify_delivery(queue_entries, surface_row, marker):
    """★순수 판정(B11) — 주입 verdict 타임아웃 시 '무엇이 실패했는가'를 타입으로 가른다.

    종전 보고는 "유실"이었지만 재검증이 확정한 실체는 '무기한 지연 + 미배달/배달-무ack **구분
    불가**'다. 구분이 없으면 처방이 갈린다:
      pending           = 큐에 아직 남아 있다 → **재전송 금지**(맹목 재전송이 wakeup 홍수의 원인).
      dropped           = 큐도 비었고 좌석도 죽었다 → 재기동 격상(재주입 무의미).
      delivered_no_ack  = 배달됐으나 ack 없음 → **멱등 가드 1회** 재주입 후 증거 동봉 에스컬레이션.

    queue_entries: `cys queue list --surface <ref>` 파싱 결과(preview 문자열 목록).
    surface_row  : cys_list_rows() 의 해당 행(None=좌석 소멸).
    marker       : 우리 주입문에서 뽑은 식별 조각(preview 는 80자 절단이므로 앞부분에서 취한다).
    """
    if any(marker and marker in (p or "") for p in queue_entries):
        return DELIVERY_PENDING, "큐에 주입문 잔존(미배달·대기) — 재전송 금지"
    if surface_row is None or surface_row.get("exited") is not False:
        return DELIVERY_DROPPED, "큐 비었고 좌석 소멸/종료 — 배달 유실(재기동 격상)"
    return DELIVERY_DELIVERED_NO_ACK, "큐 비었고 좌석 생존 — 배달됨·ack 부재(멱등 1회 재주입)"


def queue_previews(surface_ref, timeout=8):
    """preview 열 목록. 조회·판독 실패(None)는 빈 큐와 구별한다."""
    rc, out, _ = run(["cys", "queue", "list", "--surface", surface_ref], timeout=timeout)
    if rc != 0 or not out.strip():
        return None
    if out.strip() == "(queue empty)":
        return []
    previews = []
    for ln in out.splitlines():
        cols = ln.split("\t")
        if len(cols) < 4:
            return None
        if cols[3] or len(cols) > 4:  # 4열의 빈 preview 만 제외 · 현행 6열은 본문 없이도 한 건
            previews.append(cols[3])
    return previews


# ─────────────────── 주입 ───────────────────
def awaken_message(role):
    name, state = ROLE_DIRECTIVE.get(role, ("해당 역할 절대지침", "working"))
    # ★claim-role 은 *풀 role* 그대로(reviewer-gemini/reviewer-codex) — generic 'reviewer' 금지(codex R1 결함3).
    return (
        "너는 이 cys 워크스페이스의 %s 노드다. 즉시 각성하라: "
        "① pack 디렉티브 폴더의 %s 문서와 soul 헌장을 읽고 정체를 확정 "
        "② cys claim-role %s 로 역할 확인(이미 보유 시 cys list 로 확인만) "
        "③ cys set-status --state %s --context 5 로 생존 신호 발신 "
        "④ 너의 TODO 파일 확인·복원 "
        "⑤ 각성 완료를 'cys send --to master' 후 'cys send-key --to master Return' 으로 master 에게 push 보고하라."
        % (role, name, role, state)
    )


def inject(role, msg, attempts=4, *, surface=None):
    """★`cys send --queued` 단일경로(codex R2 결함4): 큐는 대상이 조용해질 때 메시지+자동 Return 을
    원자적으로 배달한다 → typing_guard 우회(F1)·Return 분리 실패로 인한 중복 입력 위험 제거.
    (idle-then-inject 로 이미 안착했으므로 큐는 즉시 배달된다.)

    ★T-0147-2 층1 **I7 — 인벤토리 예외(명시)**: 이 경로(부트·restore·디렉티브 주입)는 master
    stdin 주입자 인벤토리의 I7 이고 **W5 범위 밖**이다. 근거는 정의다 — W5 가 재는 것은
    "정상 대기 상태의 반복 wake"이고, 부트 시점 각성 주입은 **정상 대기가 시작되기 전**에
    끝난다(주기적이지도, 조건 지속형도 아니다). 강등 대상이 아니라 계수 밖이라는 뜻이며,
    은닉이 아니라 등재된 예외다(설계 층1 표 I7)."""
    target = ["--surface", surface] if surface else ["--to", role]
    for i in range(attempts):
        rcq, _, errq = run(["cys", "send", "--queued", *target, msg], timeout=12)
        if rcq == 0:
            return True, "주입 큐 등록(자동 Return 배달·시도 %d)" % (i + 1)
        if i + 1 < attempts:  # 마지막 실패 뒤에는 백오프할 다음 시도가 없다
            time.sleep(2)
    return False, "주입 실패(%d회·큐 등록 실패: %s)" % (attempts, (errq or "").strip()[:80])


# ─────────────────── 회수(F5) ───────────────────
# ── ★v115-dept A2·B8: 부서 좌석 폴더 · 부팅 유예 · 빈 좌석 처분 ──
# 실사고(1.1.4 VM 904 §5-②): 부서 CSO 가 부팅 3분차의 빈 부서장 좌석을 고장으로 읽고 `--reclaim` 한 뒤
# `--cwd` 없이 다시 띄워 좌석이 홈 cwd 빈 셸로 굳었다. 그리고 편성(formation)은 빈 master 좌석을
# 「입양」해 claude 없는 셸에 각성문만 넣었다(큐 7건 적체) — 부서장 좌석을 아무도 띄우지 않았다.
# 설계 확정(master 2026-09-22): 부서장 좌석은 부서 편성이 띄운다.
SEAT_BOOT_GRACE_ENV = "CYS_SEAT_BOOT_GRACE_S"
SEAT_BOOT_GRACE_S_DEFAULT = 180.0
# 빈 좌석 승계(surface.create takeover_empty_seat)를 데몬이 허용하는 역할 = privileged role 뿐
# (handlers.rs surface.create `matches!(role, "master" | "cso")`). 그 밖의 역할은 승계가 없어
# 새 좌석을 띄우면 옛 빈 좌석이 같은 role 로 남는다 — 먼저 회수(reap)하고 띄운다.
SEAT_TAKEOVER_ROLES = ("master", "cso")


def seat_boot_grace_s():
    """부팅 유예(초) — env 로 조정 · 음수·비수치는 기본값(조용한 0 접힘 금지)."""
    raw = os.environ.get(SEAT_BOOT_GRACE_ENV)
    try:
        v = float(raw) if raw not in (None, "") else SEAT_BOOT_GRACE_S_DEFAULT
    except ValueError:
        return SEAT_BOOT_GRACE_S_DEFAULT
    return v if v >= 0 else SEAT_BOOT_GRACE_S_DEFAULT


def seat_in_boot_grace(status, role, now=None, grace=None):
    """빈 좌석이 아직 부팅 유예 안인가 — **순수함수**(self_test·시험 대상).

    참 = 좌석 사실이 "empty" 이고 그 좌석이 만들어진 지 grace 초가 안 됐다. 이 동안은 회수(kill)도
    재기동도 하지 않는다 — 편성이 막 띄우는 중이거나 사람이 연결하는 중일 수 있다.
    좌석 차원이 없거나(구 데몬) created_at 이 없으면 **아무 말도 하지 않는다**(False) — 필드 부재를
    판정으로 융합하지 않는다(seat_state·awakened_at 과 같은 단방향 규약)."""
    if seat_state(status, role) != "empty":
        return False
    s = status_surface(status, role) or {}
    ca = s.get("created_at")
    if not isinstance(ca, (int, float)) or isinstance(ca, bool) or ca <= 0:
        return False
    now = time.time() if now is None else now
    grace = seat_boot_grace_s() if grace is None else grace
    return (now - ca) < grace


def empty_seat_action(status, role, now=None, grace=None):
    """좌석은 있으나 비어 있을 때(자손 0 · 커널 사실) 무엇을 하나 — **순수함수**.

    반환: None(비해당 — 좌석이 없거나 비어 있지 않다 → 종전 흐름) ·
          "hold-grace"(유예 안 · 아무것도 안 함) ·
          "takeover"(privileged 역할 — launch-agent 가 빈 좌석을 승계해 새 좌석에 기동) ·
          "reap-launch"(그 밖 역할 — 빈 좌석 회수 뒤 기동).
    ★빈 셸에 각성문을 넣는 「입양」은 빈 좌석에서는 절대 고르지 않는다(claude 가 없어 큐만 쌓인다).
    ★유예 예외: 에이전트가 한 번도 붙지 않은 좌석(agent=None — 부서 allocate 가 만든 부서장 빈 셸)을
      privileged 역할로 승계하는 것은 **기동**이지 회수가 아니다 — 편성이 그 좌석을 채우는 정당한
      주체이므로 유예를 기다리지 않는다. 에이전트가 붙었다 죽은 좌석(B8)과 회수 경로는 유예 뒤에만."""
    if seat_state(status, role) != "empty":
        return None
    s = status_surface(status, role) or {}
    fresh_shell = s.get("agent") is None
    if role in SEAT_TAKEOVER_ROLES and fresh_shell:
        return "takeover"
    if seat_in_boot_grace(status, role, now=now, grace=grace):
        return "hold-grace"
    return "takeover" if role in SEAT_TAKEOVER_ROLES else "reap-launch"


def settle_unknown_seat(status, role, requery, tick_s=1.0, *, max_wait_s):
    """★v115r3-d7(D7⑴): 좌석 사실이 "unknown" 이면 워치독이 채울 때까지 재조회한다(유계).

    데몬의 seat_cache 는 좌석 생성 시 0(Unknown)이고 첫 워치독 틱(≤SEAT_WATCHDOG_TICK_S)이 처음
    채운다. 부서 allocate 직후 편성이 바로 부르면 스냅샷은 늘 "unknown" 이라 empty_seat_action 이
    None(비해당)을 돌려주고, 흐름이 입양-주입으로 떨어져 **claude 없는 빈 셸에 각성문을 넣었다**
    (09-22 VM 교육부 505B · rc=1 → 「기동=cso,worker」 · 부서장 공백 최대 5분55초).
    ★판정을 바꾸지 않는다 — 판정에 필요한 사실이 도착할 때까지 기다릴 뿐이다. 기다려도 unknown 이면
      스냅샷을 그대로 돌려주고 종전 흐름에 맡긴다(프로브 실패의 처분은 이 함수 소관이 아니다).
    requery() → status(dict|None) — 주입 가능(밀폐 시험). 반환: (status, reason|None)."""
    if seat_state(status, role) != LIVENESS_UNKNOWN:
        return status, None
    # 대상 = 에이전트가 한 번도 붙지 않은 좌석(allocate 가 만든 빈 셸)뿐 — 에이전트 좌석의 unknown 은
    #   종전 흐름 그대로(master 지시 c22f2860: seat=unknown ∧ agent None).
    if (status_surface(status, role) or {}).get("agent") is not None:
        return status, None
    # agy 2R #1: 상한은 호출자가 늘 준다(남은 데드라인 · 필수 키워드) — 호출처 0 인 기본 분기는 두지 않는다.
    limit = float(max_wait_s)
    waited, st = 0.0, status
    while waited < limit:
        # agy 1R #2: 마지막 조각은 남은 상한만큼만 — 틱을 통째로 자면 호출자 데드라인을 넘는다.
        step = min(tick_s, limit - waited)
        time.sleep(step)
        waited += step
        st2 = requery()
        if st2 is not None:
            st = st2
        if seat_state(st, role) != LIVENESS_UNKNOWN:
            return st, "좌석 판정 unknown → %.0fs 뒤 %s(워치독 채움)" % (waited, seat_state(st, role))
    return st, "좌석 판정 unknown → %.0fs 대기에도 미해소 — 종전 흐름" % waited


# ── ★v116-pack D1 #4: 역할 없이 남은 빈 에이전트 좌석(claude 가 죽고 남은 셸) 회수 ──
# 실측(D1-daemon.md:44): 워커 claude kill -9 → +61s 데드맨이 역할만 걷고 셸은 남김 → 편성 심박이 새 좌석을
# 세운 뒤에도 옛 빈 셸이 영구 누적. B8(reap-launch)은 「그 역할을 쥔 좌석」만 보므로 역할이 걷힌 좌석은 못 본다.
# 유예 = 10분(600s · master#f5ba25d5 m-1 판정 · 구 A-2 2분). 역할은 이미 새 창이 이어받으므로 급할 이유가 없고,
#   claude 가 죽은 뒤 오류 화면을 읽거나 찍어 두는 사람의 스크롤백을 지킨다. 실제 회수는 「사망 +10분 이후 첫 심박」.
# ★4군 ④(산 좌석 닫힘 0) 방어선: ①seat=="empty" ②역할 없음(역할 가진 좌석은 절대 대상 아님 — 부서 만들기의
#   빈 셸 master 도 제외) ③에이전트 메타 필수(사용자가 연 평범한 창 제외) ④닫기 직전 같은 pid 재조회
#   ⑤뿌리 프로세스가 셸이고 자식 0(ps) — 데몬 seat 는 뿌리 pid 의 자손만 세서, 뿌리가 claude 자신인 좌석
#   (`new-surface --cmd claude`)은 산 채로 empty 로 보인다(governance.rs seat_state). agent_alive 는 쓰지 않는다
#   (설치본 1.0.2 에서 산 claude 가 None/False 로 보이는 퇴행 = 오판 경로 · HANDOFF-v116-pack §2).
SEAT_ORPHAN_GRACE_ENV = "CYS_SEAT_ORPHAN_GRACE_S"
SEAT_ORPHAN_GRACE_S_DEFAULT = 600.0
_ORPHAN_SHELLS = ("zsh", "bash", "sh", "dash", "fish", "ksh", "tcsh", "csh", "nu", "xonsh", "elvish", "pwsh")


def _orphan_shell_names():
    """좌석 뿌리로 인정할 셸 이름 — 고정 목록 + 사용자 셸(`CYS_SHELL`·`SHELL` basename · 데몬 default_shell 과 같은 원천).
    ★Fable 1R M-1: 목록 밖 셸(nushell 등) 사용자는 뿌리 확인이 늘 거짓 → B8 승계·회수가 영구 보류됐다."""
    names = set(_ORPHAN_SHELLS)
    for k in ("CYS_SHELL", "SHELL"):
        v = (os.environ.get(k) or "").strip()
        if v:
            b = os.path.basename(v.split()[0]).lstrip("-")
            names.add(b[:-4] if b.lower().endswith(".exe") else b)
    # 에이전트 바이너리는 어떤 경로로도 셸로 인정하지 않는다(SHELL=claude 같은 설정이 산 좌석을 빈 셸로 만들지 않게).
    agents = {c for v in AGENT_COMM.values() for c in v} | {"node"}
    return names - agents


def seat_orphan_grace_s():
    """빈 에이전트 좌석 회수 유예(초) — env 로 조정 · 음수·비수치는 기본값(seat_boot_grace_s 와 같은 규약)."""
    raw = os.environ.get(SEAT_ORPHAN_GRACE_ENV)
    try:
        v = float(raw) if raw not in (None, "") else SEAT_ORPHAN_GRACE_S_DEFAULT
    except ValueError:
        return SEAT_ORPHAN_GRACE_S_DEFAULT
    return v if v >= 0 else SEAT_ORPHAN_GRACE_S_DEFAULT


def _path_under(path, base):
    """path 가 base 자신이거나 그 아래인가(접두만 같은 형제 폴더 제외)."""
    import unicodedata
    # Fable 1R m-2: 심링크(/var↔/private/var)·한글 NFD(Finder)·NFC 가 섞여도 같은 폴더로 본다.
    p = unicodedata.normalize("NFC", os.path.realpath(path))
    b = unicodedata.normalize("NFC", os.path.realpath(base))
    return p == b or p.startswith(b.rstrip(os.sep) + os.sep)


def orphan_seat_verdict(s, dept_cwd, grace):
    """이 좌석이 회수 대상인가 — **순수함수**(status 한 행 · 부서 폴더 · 유예). 반환 (bool, 사유)."""
    if s.get("exited") is not False:
        return False, "exited"
    if s.get("role"):
        return False, "has_role"
    if not s.get("agent"):
        return False, "no_agent_meta"
    if s.get("seat") != "empty":
        return False, "seat_%s" % s.get("seat")
    idle = s.get("idle_secs")
    if not isinstance(idle, (int, float)) or isinstance(idle, bool) or idle < grace:
        return False, "in_grace"
    if s.get("queue_depth") != 0:
        return False, "queue"
    cwd = s.get("cwd")
    if not dept_cwd or not isinstance(cwd, str) or not cwd or not _path_under(cwd, dept_cwd):
        return False, "outside_dept"
    return True, None


def root_is_bare_shell(pid, runner=None):
    """커널에 직접 묻는다: 뿌리 프로세스 이름이 셸이고 자식이 0 인가. True/False · None = 판정 불가."""
    runner = runner or run
    rc, out, _ = runner(["ps", "-o", "comm=", "-p", str(pid)], timeout=5)
    if rc != 0 or not (out or "").strip():
        return None
    name = os.path.basename(out.strip().splitlines()[0].strip()).lstrip("-")
    if name not in _orphan_shell_names():
        return False
    rc2, _, _ = runner(["pgrep", "-P", str(pid)], timeout=5)
    if rc2 == 1:     # pgrep: 일치 없음 = 자식 0
        return True
    if rc2 == 0:
        return False
    return None


def seat_root_block(pid, runner=None, os_name=None):
    """B8(승계·reap-launch) 전 뿌리 확인 — None = 진행 가능 · 문자열 = 보존 사유.
    윈도(ps 없음)는 종전 동작 유지(None) — 윈도 좌석 뿌리는 launch-agent 셸이다(HANDOFF-v116-pack §3-3 결함 ⑶)."""
    if (os_name or os.name) == "nt":
        return None
    if not isinstance(pid, int):
        return "root_unknown"
    bare = root_is_bare_shell(pid, runner)
    if bare is True:
        return None
    return "root_not_bare_shell" if bare is False else "root_unknown"


def reap_orphan_seats(socket=None, now=None, grace=None, dept_cwd=None, status_fn=None, list_fn=None,
                      runner=None, os_name=None, registry_cwd_fn=None):
    """부서 소켓의 빈 에이전트 좌석을 회수한다. 반환 {"reaped": [ref], "kept": [[ref, 사유]], "skipped"?: 사유}.
    모든 외부 접촉은 주입 가능(밀폐 시험). 판정 불가·조회 실패 = 아무것도 안 닫는다(오폭보다 미집행)."""
    out = {"reaped": [], "kept": []}
    if (os_name or os.name) == "nt":
        out["skipped"] = "windows"   # ps·pgrep 없음 = ⑤를 못 잰다 → 회수 안 함
        return out
    runner = runner or run
    status_fn = status_fn or cys_status
    list_fn = list_fn or cys_list_probe
    grace = seat_orphan_grace_s() if grace is None else grace
    dept_cwd = dept_cwd or (registry_cwd_fn or dept_registry_cwd)(socket)
    if not dept_cwd:
        out["skipped"] = "no_dept_cwd"
        return out
    st = status_fn()
    if not isinstance(st, dict):
        out["skipped"] = "status_unavailable"
        return out
    ok, rows = list_fn()
    if not ok:
        out["skipped"] = "list_unavailable"
        return out
    pids = {r.get("surface_ref"): r.get("pid") for r in rows}
    for s in st.get("surfaces") or []:
        hit, _ = orphan_seat_verdict(s, dept_cwd, grace)
        if not hit:
            continue
        ref = s.get("surface_ref")
        pid = pids.get(ref)
        if not isinstance(pid, int):
            out["kept"].append([ref, "pid_unknown"])
            continue
        bare = root_is_bare_shell(pid, runner)
        if bare is not True:
            out["kept"].append([ref, "root_not_bare_shell" if bare is False else "root_unknown"])
            continue
        # 닫기 직전 신선 재조회 — 같은 pid 에 대해 모든 조건을 다시(사람이 그 사이 claude 를 띄웠으면 멈춘다).
        st2 = status_fn()
        ok2, rows2 = list_fn()
        s2 = next((x for x in ((st2 or {}).get("surfaces") or []) if x.get("surface_ref") == ref), None)
        pid2 = next((r.get("pid") for r in rows2 if r.get("surface_ref") == ref), None) if ok2 else None
        if (s2 is None or pid2 != pid or not orphan_seat_verdict(s2, dept_cwd, grace)[0]
                or root_is_bare_shell(pid, runner) is not True):
            out["kept"].append([ref, "recheck"])
            continue
        why_q = _seat_queue_block(ref, runner=runner)
        if why_q:
            out["kept"].append([ref, why_q])
            continue
        rc, _, _ = runner(["cys", "close-surface", ref, "--reap"], timeout=12)
        if rc == 0:
            out["reaped"].append(ref)
        else:
            out["kept"].append([ref, "close_rc=%d" % rc])
    return out


def _dept_name_of_socket(sock):
    """소켓 경로 → 부서명(`cys-dept-<name>` 성분) 또는 None — javis_bootstrap 명명 계약의 미러."""
    for part in re.split(r"[\\/]", sock or ""):
        if part.startswith("cys-dept-") and len(part) > len("cys-dept-"):
            return part[len("cys-dept-"):]
    return None


def dept_registry_cwd(socket=None, reg=None, is_dir=None):
    """부서 소켓 → 레지스트리(depts.json)의 부서 작업 폴더 또는 None — Rust `cys::dept_registry_cwd`
    (lib.rs · v114 수리 16)의 python 미러. 항목의 socket 이 같거나(칸이 없으면 이름 규약) 그 항목의
    cwd 가 **실재하는 폴더**일 때만 돌려준다. 본부 소켓·미등록·읽기 실패 = None(종전 동작)."""
    sock = socket if socket is not None else os.environ.get("CYS_SOCKET")
    if not sock:
        return None
    is_dir = is_dir or os.path.isdir
    if reg is None:
        path = os.environ.get("CYS_DEPTS_JSON") or os.path.join(os.path.expanduser("~"), ".cys", "depts.json")
        try:
            with open(path, encoding="utf-8-sig") as f:
                reg = json.load(f)
        except (OSError, ValueError):
            return None
    depts = (reg or {}).get("depts")
    if not isinstance(depts, dict):
        return None
    for name, meta in depts.items():
        meta = meta if isinstance(meta, dict) else {}
        s = meta.get("socket")
        if not (s == sock if isinstance(s, str) and s else _dept_name_of_socket(sock) == name):
            continue
        cwd = (meta.get("cwd") or "").strip() if isinstance(meta.get("cwd"), str) else ""
        return cwd if cwd and is_dir(cwd) else None
    return None


def _seat_event(role, old_ref, action, cwd):
    """빈 좌석 처분 1줄 이벤트(B8) — javis_event 버스 best-effort(부재·실패는 조용히 · 판정 무영향)."""
    mod = os.path.join(_SELF_DIR, "javis_event.py")
    if not os.path.isfile(mod):
        return False
    summary = "빈 좌석 %s(에이전트 없음) → %s · cwd=%s" % (
        old_ref, {"takeover": "승계 기동", "reap-launch": "회수 뒤 재기동",
                  "succession-reaped": "승계 뒤 옛 좌석 회수(seat.reaped_after_succession)",
                  "succession-reap-failed": "승계 뒤 옛 좌석 회수 실패"}.get(
                      action, ("좌석 보존(seat.kept) " if action.startswith("seat.kept:") else
                               "승계 뒤 옛 좌석 보존 ") + action.split(":", 1)[-1]), cwd or "(데몬 기본)")
    try:
        r = subprocess.run([sys.executable or "python3", mod, "emit", "agent.error",
                            "--field", "agent=%s" % role, "--field", "summary=%s" % summary], stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=8, **NOWIN)
        return r.returncode == 0
    except Exception:
        return False


def _seat_queue_block(old_ref, runner=None):
    """회수 전 큐 선검사(승계·reap-launch·빈 에이전트 좌석 회수 공용) — 반환 = None(큐 0 을 **잰** 경우만 회수 가능) 또는 보존 사유.
    ★`surface.close{cause:reap}`(= close-surface --reap)는 데몬이 큐를 **무조건 폐기**한다(governance.rs
    close_surface 의 pending_queue.drain) — 큐가 찬 좌석 reap 을 거부하는 것은 다른 RPC(`surface.reap`)뿐이다.
    그래서 회수 판정은 여기서 먼저 잰다: 못 쟀으면 queue_unknown, 남았으면 queue_nonempty(N) = 보존."""
    rc, out, _ = (runner or run)(["cys", "queue", "list", "--surface", old_ref], timeout=8)
    queued = [ln for ln in (out or "").splitlines() if len(ln.split("\t")) >= 4]
    if rc != 0 or queued:
        return "queue_unknown" if rc != 0 else "queue_nonempty(%d)" % len(queued)
    return None


def _seat_kept_first(old_ref, kind, socket=None, clear=False):
    """보존 좌석 이벤트 1회 래치(v115-review 추가 요구 · master#58624550) — True = 이번이 첫 보고(또는 사유 종류가
    바뀜)라 이벤트를 쏜다 · False = 같은 좌석·같은 사유를 이미 알렸다(심박마다 같은 이벤트 반복 금지).
    저장 = <CYS_STATE_DIR or ~/.cys/state>/seat-kept/<소켓 키>.json {좌석: 사유 종류} · clear=True 는 그 좌석 항목 삭제.
    ★시도 반복의 유계는 formation 시도 원장(_attempt_gate · 역할당 3회/6h)이 이미 진다 — 여기는 알림만 막는다.
    읽기·쓰기 실패 = True(알림을 잃는 쪽보다 한 번 더 알리는 쪽이 안전)."""
    sock = socket if socket is not None else (os.environ.get("CYS_SOCKET") or "base")
    root = os.path.join(os.environ.get("CYS_STATE_DIR") or os.path.join(os.path.expanduser("~"), ".cys", "state"),
                        "seat-kept")
    path = os.path.join(root, re.sub(r"[^A-Za-z0-9._-]", "_", sock)[-120:] + ".json")
    try:
        with open(path, encoding="utf-8") as f:
            seen = json.load(f)
        if not isinstance(seen, dict):
            seen = {}
    except FileNotFoundError:
        seen = {}
    except Exception:
        return True
    if clear:
        if old_ref not in seen:
            return False
        seen.pop(old_ref, None)
    elif seen.get(old_ref) == kind:
        return False
    else:
        seen[old_ref] = kind
    try:
        import javis_lock   # 유일 tmp(mkstemp)+os.replace 공용 헬퍼 — 고정 .tmp 공유 스테이징 금지(H-CONC-3)
        javis_lock.atomic_write_text(path, json.dumps(seen, ensure_ascii=False))
    except Exception:
        pass
    return True


def _saved_list_block(role, agent, cwd=None):
    """★조각 1: reap-launch 회수 전 확인 — None = 회수 가능 · 문자열 = 보류 사유. 뒤이은 `launch-agent --resume-saved` 와 같은 판정이다.
    회수 뒤의 launch-agent 가 rc 93 으로 멈추면 좌석만 잃는다. `resume-check` 를 모르는 옛 cys 만 종전대로 지나가고
    그 밖의 실패(시간 초과 포함)는 목록을 모르는 것으로 친다."""
    cmd = ["cys", "daemon", "resume-check", "--role", role, "--agent", agent]
    if cwd:
        cmd += ["--cwd", cwd]
    rc, _, err = run(cmd, timeout=12)
    if rc == 0 or (rc == 2 and "unrecognized subcommand 'resume-check'" in (err or "")):
        return None
    lines = [ln.strip() for ln in (err or "").splitlines() if ln.strip()]
    return lines[-1][:200] if lines else "저장 목록 확인 실패(rc=%d)" % rc


def _reap_after_succession(role, old_ref, old_pid=None):
    """승계 뒤 role 없는 옛 빈 셸 좌석 정리(v115-dept · master#0e579100) — 반환 = 기록 1줄.
    큐가 **비었다고 잴 수 있을 때만** close-surface --reap(best-effort). 큐가 남았거나 못 쟀으면 보존 —
    close-surface --reap 은 데몬이 큐를 무조건 폐기하므로 선검사가 유일한 방어다(_seat_queue_block ·
    큐 이전 = 범위 밖 · 메시지 유실 금지)."""
    why = _seat_queue_block(old_ref)
    # ★v116-pack(Fable 1R M-2): 승계 앞 뿌리 확인과 여기 사이엔 launch-agent(최대 80s)+폴링 창이 있다 — 그 사이
    #   사람이 옛 셸에서 claude 를 띄웠으면 역할은 이미 넘어가 있어도 산 좌석이다. 같은 pid · 뿌리 = 빈 셸을 다시 본다.
    if not why and old_pid is not None and os.name != "nt":
        row = next((r for r in cys_list_rows() if r["surface_ref"] == old_ref), None)
        exited = bool(row and row.get("exited"))   # Fable R2 m-6: 그 사이 죽은(exited) 옛 좌석은 산 좌석이 아니다 → 회수
        if not exited and (_pid_for_surface_ref(old_ref) != old_pid or root_is_bare_shell(old_pid) is not True):
            why = "root_recheck"
    if why:
        _seat_event(role, old_ref, "succession-kept:" + why, None)
        return "%s 옛 빈 좌석 보존(사유=%s)" % (old_ref, why)
    rc_r, _, _ = run(["cys", "close-surface", old_ref, "--reap"], timeout=12)
    _seat_event(role, old_ref, "succession-reaped" if rc_r == 0 else "succession-reap-failed", None)
    return "%s 옛 빈 좌석 회수(reap rc=%d · 큐 0)" % (old_ref, rc_r)


def _reclaim_verdict(fresh_st, role, pid, cur_pid, now=None, grace=None):
    """kill 직전 최종 허용 판정 — **순수함수**(cys 호출·부작용 0·self_test 결정론 대상).
    입력의 fresh_st·cur_pid 는 호출부가 *신선하게* 조회해 넘긴다(조회는 부작용이라 밖에 둔다).
    반환: "kill" | "hold-alive" | "hold-grace" | "hold-pid" | "hold-status".
    ★보류 우선 원칙: 조금이라도 불확실하면 살려둔다 — 죽은 노드를 못 죽이는 손해(재시도 가능)
    보다 산 노드를 죽이는 손해(작업 소실·비가역)가 훨씬 크다.
    ★v115-dept A2: 부팅 유예 안의 빈 좌석은 회수 금지(hold-grace) — 부팅 3분차 빈 부서장 좌석 오판 회수 차단."""
    if fresh_st is None:
        return "hold-status"          # 상태 불명 → 판단 불가 → 보존
    if node_alive(fresh_st, role):
        return "hold-alive"           # 되살아났다 → 오살 직전 회피
    if seat_in_boot_grace(fresh_st, role, now=now, grace=grace):
        return "hold-grace"           # 막 만들어진 빈 좌석 → 편성·사람이 채우는 중일 수 있다
    if not pid or cur_pid != pid:
        return "hold-pid"             # pid 가 갈렸다 → 엉뚱한 프로세스 종료 방지
    return "kill"



def reclaim(role, emit):
    """막힌(죽은) 미각성 surface 결정론 회수. ★node_alive(orchestra 와 동일 술어)가 True 면 절대 종료
    금지 — 건강한 quiet 노드 오살 차단(codex R2 결함2·4). 기대 agent 는 ROLE_AGENT 로 강제(인자 불신·R2 #5).
    종료 직전 surface_ref·pid 재확인(R2 #4)."""
    st = cys_status()
    if st is None:
        emit("reclaim", "cys status 실패 — 회수 보류")
        return 2
    if node_alive(st, role):
        ready, why = awake_ready(st, role)
        emit("reclaim", "%s 는 생존(%s) — 회수 대상 아님(중단)" % (role, why if ready else "quiet_but_alive"))
        return 1
    row = role_surface_row(role)
    if row is None:
        emit("reclaim", "%s role 보유 surface 없음 — 회수 불필요" % role)
        return 0
    exp_agent = ROLE_AGENT.get(role, "")   # ★인자 --agent 불신·role 기대 agent 강제
    ref, pid = row["surface_ref"], row["pid"]
    # 종료 직전 재확인: 같은 surface_ref 의 현재 pid 가 동일한가
    if _pid_for_surface_ref(ref) != pid or not pid:
        emit("reclaim", "%s pid 불일치/부재 — 회수 보류(잘못된 종료 방지)" % ref)
        return 1
    # ★오살 창 축소(2026-07-29 현장 결함 2호) — **완전 차단이 아니다**(codex R1 minor).
    # 재조회와 _kill 사이에도 창은 남는다(TOCTOU 는 원리상 소거 불가·OS 원자 연산 부재).
    # 여기서 하는 일은 그 창을 status 1회 왕복 길이로 *좁히는* 것뿐이다.
    # 결함 2호는 생존 매처가 확장자를 벗기지 않아 agent_alive 를 *영구* false 로 만들어
    # '오판→오살' 사슬을 성립시켰다 — 창이 좁든 넓든 판정이 상시 거짓이면 무의미했다.
    # 매처 수리(governance.rs 확장자 정규화)로 agent_alive 가 신뢰 가능해진 지금에야
    # 이 재조회가 실질 효과를 갖는다(수리 1이 선행 조건).
    # ★새 판정 규칙 도입 없음 — 동일한 node_alive 술어를 신선한 status 로 한 번 더 물을 뿐.
    verdict = _reclaim_verdict(cys_status(), role, pid, _pid_for_surface_ref(ref))
    if verdict != "kill":
        emit("reclaim", {
            "hold-status": "%s kill 직전 status 재조회 실패 — 회수 보류(불확실할 땐 보존)" % ref,
            "hold-alive": "%s 가 kill 직전 재조회에서 생존 — 회수 중단(오살 창 축소)" % role,
            "hold-grace": "%s 는 부팅 유예(%.0fs) 안의 빈 좌석 — 회수 금지(편성·사람이 채우는 중일 수 있다 · "
                          "유예 뒤에도 비어 있으면 그때 근거 로그와 함께 판단)" % (ref, seat_boot_grace_s()),
            "hold-pid": "%s kill 직전 pid 재확인 불일치 — 회수 보류(엉뚱한 pid 종료 방지)" % ref,
        }[verdict])
        return 1
    # ★G24: 1차 그레이스풀은 **효과가 있는 플랫폼에서만** 시도한다. 무효 플랫폼에서는 시도했다고
    #   기록하지 않고(보고=실측), 사유를 남긴 뒤 강제 단계로 직행한다(무의미한 1.5s 지연 제거).
    if GRACEFUL_KILL_SUPPORTED:
        _kill(pid)
        time.sleep(1.5)
        need_force = role_surface_row(role) is not None and _pid_for_surface_ref(ref) == pid
    else:
        emit("reclaim", GRACEFUL_KILL_NOOP_REASON)
        need_force = True
    if need_force:
        _kill(pid, force=True)
        time.sleep(1.5)
    if role_surface_row(role) is None:
        emit("reclaim", "%s(pid=%s·exp_agent=%s) 종료·role 해제 완료 — 헬퍼로 재기동 가능"
             % (ref, pid, exp_agent))
        return 0
    emit("reclaim", "%s 종료했으나 role 미해제 — 수동 점검 필요" % ref)
    return 1


# ─────────────────── self-test(순수함수 회귀) ───────────────────
def self_test():
    fails = []

    def chk(cond, msg):
        if not cond:
            fails.append(msg)

    # agent 매칭: basename 동등·빈/미지/오매칭 차단(R1 결함2·R2 논쟁점)
    chk(_comm_matches("/x/bin/codex", "codex") is True, "codex 매칭 실패")
    chk(_comm_matches("node", "codex") is False, "node→codex 오매칭")
    chk(_comm_matches("/x/bin/agy", "gemini") is True, "agy(gemini) 매칭 실패")
    chk(_comm_matches("my-claude-helper", "claude") is False, "substring 오매칭(my-claude-helper)")
    chk(_comm_matches("anything", "") is False, "빈 agent wildcard 오탐")
    chk(_comm_matches("claude", None) is False, "None agent wildcard 오탐")
    chk(process_present(123, "") is False, "빈 agent process_present 오탐")

    # ★확장자 정규화 파리티(2026-07-29 현장 결함 2호): Windows comm 은 `claude.exe` 로 관측된다.
    chk(_comm_matches("claude.exe", "claude") is True, "claude.exe 정규화 실패(기본설정 잠복결함)")
    chk(_comm_matches("C:\\Users\\x\\.local\\bin\\claude.exe", "claude") is True,
        "Windows 전체경로 basename 분해 실패")
    chk(_comm_matches("CLAUDE.EXE", "claude") is True, "comm 대소문자 무시 회귀")
    chk(_comm_matches("agy.exe", "gemini") is True, "agy.exe(gemini) 정규화 실패")
    chk(_comm_matches("codex.cmd", "codex") is True, "codex.cmd 정규화 실패")
    # ★개명 래퍼명은 여기서 여전히 False — 이 함수는 *정본 바이너리명* 동등 비교이고,
    #   래퍼명(`claude-2`) 매칭은 cysd 의 cmdline_matches_agent 책임이다(역할 경계 박제).
    chk(_comm_matches("claude-2.cmd", "claude") is False, "래퍼명이 정본명 비교를 통과(경계 붕괴)")
    # 등록 외 확장자는 이름 본체 — strip 금지(무관 파일 오판 차단)
    chk(_comm_matches("claude.something", "claude") is False, "미등록 확장자 strip 오탐")
    chk(_comm_matches("claude.backup", "claude") is False, "미등록 확장자 strip 오탐(.backup)")
    chk(_comm_matches("/usr/local/bin/.cmd", "claude") is False, "도트파일 strip 후 빈이름 오탐")
    chk(_comm_matches("my-claude-helper.exe", "claude") is False, "substring 오매칭(확장자 경유)")

    # ★_reclaim_verdict 4분기(codex R1 minor·missing3): kill 직전 최종 게이트를 순수함수로
    #   떼어내 cys 스텁 없이 결정론 검증한다. 픽스처는 _pid_for_surface_ref 호출 전에
    #   단락되도록 구성(agent_alive=True 는 awake_ready 즉시 True / status=None 은 상태 부재 즉시 False).
    v_alive = {"surfaces": [{"role": "cso", "exited": False, "agent_alive": True}]}
    v_dead = {"surfaces": [{"role": "cso", "exited": False, "agent_alive": False, "status": None}]}
    chk(_reclaim_verdict(None, "cso", 100, 100) == "hold-status", "status 실패인데 kill 허용")
    chk(_reclaim_verdict(v_alive, "cso", 100, 100) == "hold-alive", "생존 노드에 kill 허용(오살)")
    chk(_reclaim_verdict(v_dead, "cso", 100, 999) == "hold-pid", "pid 불일치인데 kill 허용")
    chk(_reclaim_verdict(v_dead, "cso", 0, 0) == "hold-pid", "pid 부재인데 kill 허용")
    chk(_reclaim_verdict(v_dead, "cso", 100, 100) == "kill", "죽은 노드 회수 불가(회수 마비)")
    # 우선순위: 생존 판정이 pid 불일치보다 앞선다(어느 쪽이든 보류라 결과 동일 — 계약 고정)
    chk(_reclaim_verdict(v_alive, "cso", 100, 999) == "hold-alive", "보류 사유 우선순위 계약 이탈")
    # ★W2 Unknown 이원 규칙의 파괴 경로 절반: 좌석 판정불가는 **무조건 hold**(fail-closed).
    v_unknown_seat = {"surfaces": [{"role": "cso", "exited": False, "agent_alive": False,
                                    "status": None, "seat": "unknown"}]}
    chk(_reclaim_verdict(v_unknown_seat, "cso", 100, 100) == "hold-alive",
        "좌석 판정불가(unknown)인데 kill 허용 — 파괴 경로 fail-closed 위반(오살)")
    # 좌석이 명시적으로 empty 면 죽음 확정 — 회수 가능(가용성 보존)
    v_empty_seat = {"surfaces": [{"role": "cso", "exited": False, "agent_alive": False,
                                  "status": None, "seat": "empty"}]}
    chk(_reclaim_verdict(v_empty_seat, "cso", 100, 100) == "kill",
        "좌석 empty(죽음 확정)인데 회수 거부 — 막힌 좌석 영구화")

    # awake_ready: 프로세스 제외·fresh/stale 구분(R1 결함1)
    only_proc = {"surfaces": [{"role": "cso", "exited": False, "agent_alive": None, "status": None}]}
    chk(awake_ready(only_proc, "cso")[0] is False, "프로세스만으로 awake 오판(주입 skip 위험)")
    chk(awake_ready({"surfaces": [{"role": "cso", "exited": False, "agent_alive": True}]}, "cso")[0] is True,
        "agent_alive awake 미인정")
    fresh = {"surfaces": [{"role": "cso", "exited": False, "agent_alive": None,
                           "status": {"age_secs": 10, "state": "working"}}]}
    chk(awake_ready(fresh, "cso")[0] is True, "fresh set-status awake 미인정")
    stale = {"surfaces": [{"role": "cso", "exited": False, "agent_alive": None,
                           "status": {"age_secs": 9999, "state": "working"}}]}
    chk(awake_ready(stale, "cso")[0] is False, "stale set-status awake 오인정")

    # reviewer claim-role 풀네임(R1 결함3)·각성 메시지 .md 미포함(F4)
    chk("cys claim-role reviewer-codex" in awaken_message("reviewer-codex"), "reviewer-codex claim 풀네임 누락")
    chk("cys claim-role reviewer-gemini" in awaken_message("reviewer-gemini"), "reviewer-gemini claim 풀네임 누락")
    chk("claim-role reviewer " not in awaken_message("reviewer-codex"), "generic reviewer claim 잔존")
    chk(".md" not in awaken_message("cso"), "각성 메시지 .md 포함(헌법가드 오탐)")
    # ★무구독 폴백 슬롯(2026-06-14): Claude 대체 리뷰어 역할이 claude 로 매핑·REVIEWER 각성
    chk(ROLE_AGENT.get("reviewer-claude-1") == "claude", "reviewer-claude-1 agent 매핑 누락")
    chk(ROLE_AGENT.get("reviewer-claude-2") == "claude", "reviewer-claude-2 agent 매핑 누락")
    chk("cys claim-role reviewer-claude-1" in awaken_message("reviewer-claude-1"), "reviewer-claude-1 claim 풀네임 누락")
    chk("REVIEWER" in awaken_message("reviewer-claude-2"), "reviewer-claude-2 REVIEWER 디렉티브 미지정")

    # post_inject_ack: 엄격 age<elapsed·+마진 없음(R2 결함3 — 경계 케이스 a/c)
    ackable = {"surfaces": [{"role": "cso", "exited": False, "status": {"age_secs": 3, "state": "working"}}]}
    chk(post_inject_ack(ackable, "cso", elapsed=20) is True, "주입후 fresh ack 미인정")
    chk(post_inject_ack(stale, "cso", elapsed=20) is False, "주입전 stale 을 ack 오인정")
    edge = {"surfaces": [{"role": "cso", "exited": False, "status": {"age_secs": 1, "state": "working"}}]}
    chk(post_inject_ack(edge, "cso", elapsed=0) is False, "age=1,elapsed=0 경계를 ack 오인정(+마진 잔존)")
    chk(post_inject_ack(edge, "cso", elapsed=1) is False, "age=1,elapsed=1(동일) ack 오인정(엄격 < 위반)")

    # ─────────── W2 보강(반전 아님): awakened_at 래치·liveness 3등급·role_family·배달 3분기 ───────────
    # ★기존 균형 술어 검체(위 awake_ready 블록)는 **폐기하지 않고 폴백 검체로 보존**한다 —
    #   래치 배포 이전 기계의 정당한 동작이며, 그것이 legacy-presumed 계약의 실체다(H-PRED-3).
    def surf(**kw):
        base = {"role": "cso", "exited": False}
        base.update(kw)
        return {"surfaces": [base]}

    latched = surf(agent_alive=None, status=None, awakened_at=1_700_000_000.0)
    chk(awakened_latch(latched, "cso") == 1_700_000_000.0, "래치 값 판독 실패")
    chk(awake_ready(latched, "cso")[0] is True, "래치 존재인데 각성 미확정")
    chk(node_liveness(latched, "cso")[0] == LIVENESS_AWAKE, "래치 존재인데 awake_confirmed 아님")
    # ★단방향: 래치 부재 + agent_alive → legacy-presumed(재스폰·재주입 금지 · NOT-awake 단정 금지)
    legacy = surf(agent_alive=True, status=None)
    chk(awakened_latch(legacy, "cso") is None, "래치 부재 판독 실패")
    chk(node_liveness(legacy, "cso")[0] == LIVENESS_PRESUMED,
        "agent_alive 단독이 awake 로 계상됨(B6 오답 박제 잔존)")
    chk(awake_ready(legacy, "cso")[0] is True,
        "래치 부재+agent_alive 를 NOT-awake 로 단정(금지 방향 ⑦ 위반 — 재주입·재스폰 유도)")
    chk(node_alive(legacy, "cso") is True, "legacy-presumed 를 죽음으로 판정(오살 위험)")
    # 데몬 재시작·업그레이드 fixture: 전 팀이 래치 없음 + agent_alive True → 전원 presumed(NOT-awake 0)
    team = {"surfaces": [{"role": r, "exited": False, "agent_alive": True}
                         for r in ("cso", "worker", "reviewer-gemini", "reviewer-codex")]}
    grades = [node_liveness(team, r)[0] for r in ("cso", "worker", "reviewer-gemini", "reviewer-codex")]
    chk(all(g == LIVENESS_PRESUMED for g in grades),
        "데몬 재시작 fixture 에서 NOT-awake(absent) 오판 발생: %s" % grades)
    # fresh set-status → awake_confirmed (래치 없어도 부트 계약은 성립)
    fresh_ack = surf(agent_alive=None, status={"age_secs": 5, "state": "working"})
    chk(node_liveness(fresh_ack, "cso")[0] == LIVENESS_AWAKE, "신선 ack 가 awake_confirmed 아님")
    # 좌석 신호: occupied=presumed · empty=absent · 필드부재/unknown=unknown(판정불가 타입 분리)
    chk(node_liveness(surf(agent_alive=None, status=None, seat="occupied"), "cso")[0]
        == LIVENESS_PRESUMED, "좌석 occupied 가 presumed 아님")
    chk(node_liveness(surf(agent_alive=None, status=None, seat="empty"), "cso")[0]
        == LIVENESS_ABSENT, "좌석 empty 가 absent 아님")
    chk(node_liveness(surf(agent_alive=None, status=None, seat="unknown"), "cso")[0]
        == LIVENESS_UNKNOWN, "좌석 unknown 이 판정으로 융합됨(CS-2 위반)")
    # ★구 데몬(seat 필드 부재) = 좌석 차원 무신호 → W2 이전 결론(absent)로 흐른다.
    #   여기서 unknown 으로 융합하면 파괴 경로 hold 규칙과 맞물려 reclaim 이 영구 마비된다.
    chk(seat_state(surf(agent_alive=None, status=None), "cso") is None,
        "구 데몬 seat 필드 부재가 'unknown' 으로 융합됨(회수 마비 유발)")
    chk(node_liveness(surf(agent_alive=None, status=None), "cso")[0] == LIVENESS_ABSENT,
        "구 데몬(seat 부재)이 판정불가로 융합 — W2 이전 균형 술어 결론과 이탈")
    chk(node_liveness({"surfaces": []}, "cso")[0] == LIVENESS_ABSENT, "좌석 없음이 absent 아님")
    # ★Unknown 이원 규칙: 파괴 경로는 hold(node_alive True) / 스폰 경로는 시한부 해소(절대 unknown 반환 0)
    unk = surf(agent_alive=None, status=None, seat="unknown")
    chk(node_alive(unk, "cso") is True, "파괴 경로에서 Unknown 이 hold 되지 않음(오살 위험)")
    g1, _ = resolve_unknown_for_spawn("cso", lambda: surf(agent_alive=True, status=None), tick_s=0)
    chk(g1 == LIVENESS_PRESUMED, "워치독 1주기 재조회 해소 실패")
    g2, _ = resolve_unknown_for_spawn("cso", lambda: unk, probe=lambda: False, tick_s=0)
    chk(g2 == LIVENESS_ABSENT, "프로브 부재 관측이 결손 취급으로 이어지지 않음")
    g3, _ = resolve_unknown_for_spawn("cso", lambda: unk, probe=lambda: True, tick_s=0)
    chk(g3 == LIVENESS_PRESUMED, "프로브 관측이 생존추정으로 이어지지 않음")
    g4, _ = resolve_unknown_for_spawn("cso", lambda: None, tick_s=0)
    chk(g4 == LIVENESS_ABSENT, "잔존 불명이 스폰(가용성 우선)으로 해소되지 않음")
    chk(g4 != LIVENESS_UNKNOWN, "스폰 경로가 unknown 을 반환(시한부 해소 계약 위반)")

    # ─────────── ★(U-10) 좌석 제4 등급 gate_pending — 4상 표(Rust 배터리와 1:1) ───────────
    #   CASE-GATE-ALL/A/B/C 태그는 cys.rs `mod seat_latch_negation_tests` 의 gate_case_* 와 짝이다
    #   (짝 소실 = 파리티 붕괴이고, tests/test_seat_latch_negation.py 가 그 짝을 기계 대조한다).
    gated = surf(agent_alive=True, status=None, seat="occupied",
                 gate_pending={"gate": "disclaimer", "since": 1.0})
    # CASE-GATE-ALL: 살아 있는 관문 좌석은 제4 등급이다(종전엔 alive_presumed → '이미 가동 중').
    chk(node_liveness(gated, "cso")[0] == LIVENESS_GATED,
        "관문 보류 좌석이 제4 등급을 받지 못함(허위 already_alive 경로 잔존)")
    chk(node_liveness(gated, "cso")[0] != LIVENESS_PRESUMED,
        "관문 보류가 생존추정으로 접힘 — 충족 집합에 새어 들어간다")
    # ★★치명 앵커 ④: 충족이 아니라고 해서 **죽은 것이 아니다**. 파괴 게이트(node_alive →
    #   reclaim kill)는 반드시 생존측이어야 한다 — 여기가 뒤집히면 신규 프로필에서 관문에
    #   갇힌 4종 노드가 전부 kill 대상이 되어 '전 pane 사망(글자 0)'이 된다.
    chk(node_alive(gated, "cso") is True,
        "관문 보류 좌석을 죽음으로 판정(오살 — 치명 앵커 ④ 전 pane 사망 경로 신설)")
    chk(_reclaim_verdict(gated, "cso", 100, 100) == "hold-alive",
        "관문 보류 좌석에 kill 허용(오살) — 파괴 경로 보류 우선 위반")
    # CASE-GATE-A: null·키 부재 = 무신호(축 미도입). NOT-gated 가 아니라 **항 생략**이다 —
    #   구 데몬(키 없음) + 신 팩 혼재에서 종전 등급이 그대로 나와야 한다.
    chk(node_liveness(surf(agent_alive=True, status=None, seat="occupied"), "cso")[0]
        == LIVENESS_PRESUMED, "구 데몬(gate_pending 키 부재)에서 종전 등급이 변형됨")
    chk(node_liveness(surf(agent_alive=True, status=None, seat="occupied",
                           gate_pending=None), "cso")[0]
        == LIVENESS_PRESUMED, "null 이 종전 등급을 바꿈(항 생략 규약 위반)")
    # CASE-GATE-B: dict 가 아닌 non-null(스큐·손상)은 무신호로 접는다(fail-open → 종전 동작).
    #   'gated' 로 접으면 판정불가가 미충족을 만들어 부트 재시도 라이브락(A1)이 된다.
    for _bad in (True, "gated", 1, [], 0.5):
        chk(node_liveness(surf(agent_alive=True, status=None, seat="occupied",
                               gate_pending=_bad), "cso")[0] == LIVENESS_PRESUMED,
            "손상 gate_pending(%r)이 등급을 움직임(fail-open 방향 위반)" % (_bad,))
    # CASE-GATE-C: 래치 단방향 계약 무접촉(금지 방향 ⑦) — 각성 이력 좌석은 관문 신호가 있어도
    #   awake_confirmed 다. **오늘과 같은 결과**이고, 그 잔여는 U-11 이 다룬다.
    chk(node_liveness(surf(agent_alive=True, status=None, seat="occupied",
                           awakened_at=1_700_000_000.0,
                           gate_pending={"gate": "trust", "since": 1.0}), "cso")[0]
        == LIVENESS_AWAKE, "래치 단방향 계약이 관문 신호로 뒤집힘(금지 방향 ⑦ 위반)")
    # 롤백 킬스위치 — env 1지점으로 축 전체가 종전 판정으로 복귀한다.
    _prev_gp = os.environ.get(GATE_PENDING_ENV)
    try:
        os.environ[GATE_PENDING_ENV] = "0"
        chk(gate_pending_axis_enabled() is False, "킬스위치 '0' 이 축을 끄지 못함")
        chk(node_liveness(gated, "cso")[0] == LIVENESS_PRESUMED,
            "킬스위치 off 인데 제4 등급이 살아 있음(롤백 1지점 계약 붕괴)")
        for _loose in ("", "false", "off", "1"):
            os.environ[GATE_PENDING_ENV] = _loose
            chk(gate_pending_axis_enabled() is True,
                "느슨한 값 %r 이 축을 끔(엄격 비교 회귀 — 오타로 안전장치 소실)" % _loose)
    finally:
        if _prev_gp is None:
            os.environ.pop(GATE_PENDING_ENV, None)
        else:
            os.environ[GATE_PENDING_ENV] = _prev_gp
    chk(gate_pending_axis_enabled() is True, "킬스위치 복원 실패(테스트 오염)")
    # ★(BLOCK-3 잔여분) 마스터·강등 스위치도 **각각 단독으로** 축을 끈다 — 종전엔 축 노브만
    #   읽어서, 마스터를 눌러도 데몬이 표식을 TTL 까지 계속 내보내는 반쪽 롤백이었다.
    for _env, _on, _off, _label in (
        (BOOT_GATES_ENV, "0", ("", "false", "off", "1", " 0"), "마스터"),
        (GATE_PENDING_CLOSE_ENV, "1", ("", "true", "yes", "on", " 1"), "강등"),
    ):
        _prev = os.environ.get(_env)
        try:
            os.environ[_env] = _on
            chk(gate_pending_axis_enabled() is False,
                "%s 스위치(%s=%s)가 데몬 직렬화 축에 닿지 않음(반쪽 롤백)" % (_label, _env, _on))
            chk(node_liveness(gated, "cso")[0] == LIVENESS_PRESUMED,
                "%s 스위치 off 인데 제4 등급이 살아 있음" % _label)
            for _loose in _off:
                os.environ[_env] = _loose
                chk(gate_pending_axis_enabled() is True,
                    "%s 스위치가 느슨한 값 %r 을 받음(엄격 비교 회귀)" % (_label, _loose))
        finally:
            if _prev is None:
                os.environ.pop(_env, None)
            else:
                os.environ[_env] = _prev
    chk(gate_pending_axis_enabled() is True, "3스위치 복원 실패(테스트 오염)")

    # role_family — pack.rs:1674-1684 접두 의미 미러(master 정확일치·그 밖 접두)
    chk(role_family("master") == "master", "master 가족 판정 실패")
    chk(role_family("master-2") is None, "master 접두 관용(발권 불가 이름)")
    chk(role_family("worker-2") == "worker", "worker-2 가족 판정 실패")
    chk(role_family("cso-1") == "cso", "cso-1 가족 판정 실패")
    chk(role_family("reviewer-grok") == "reviewer", "reviewer-grok 가족 판정 실패")
    chk(role_family("reviewer-claude-1") == "reviewer", "대체 리뷰어 가족 판정 실패")
    chk(role_family("verifier") is None, "미지 role 이 가족 배정됨")
    chk(role_family("") is None and role_family(None) is None, "빈 role 가족 배정됨")
    # 의무 슬롯 충족은 정확일치+worker 접두만(G26 관용 금지)
    chk(role_matches_requirement("worker", "worker-2") is True, "worker-N dedup 수용 실패")
    chk(role_matches_requirement("cso", "cso-1") is False, "cso-1 이 의무 cso 를 충족(G26 재발)")
    chk(role_matches_requirement("reviewer-gemini", "reviewer-grok") is False,
        "reviewer-grok 이 의무 리뷰어 슬롯을 충족(G26 재발)")
    chk(requirement_satisfied("worker", {"worker-3"}) is True, "집합판 worker 접두 수용 실패")
    chk(requirement_satisfied("reviewer-codex", {"reviewer-claude-2"}) is False,
        "대체 좌석이 네이티브 의무 슬롯을 무단 충족")

    # B11 배달 3분기 — 맹목 재전송 차단의 근거
    alive_row = {"surface_ref": "surface:7", "role": "cso", "pid": 9, "exited": False}
    chk(classify_delivery(["너는 이 cys 워크스페이스의 cso"], alive_row, "너는 이 cys")[0]
        == DELIVERY_PENDING, "큐 잔존이 pending 으로 분기되지 않음(맹목 재전송 위험)")
    chk(classify_delivery([], None, "너는 이 cys")[0] == DELIVERY_DROPPED,
        "좌석 소멸이 dropped 로 분기되지 않음")
    chk(classify_delivery([], {"surface_ref": "surface:7", "exited": True}, "너는")[0]
        == DELIVERY_DROPPED, "exited 좌석이 dropped 로 분기되지 않음")
    chk(classify_delivery([], alive_row, "너는 이 cys")[0] == DELIVERY_DELIVERED_NO_ACK,
        "배달·무ack 분기 실패")
    # 래치 기반 ack — t_inject 이후 래치만 인정(과거 래치 오통과 차단)
    lt = surf(status=None, awakened_at=1000.0)
    chk(post_inject_ack(lt, "cso", elapsed=5, t_inject=900.0) is True, "주입후 래치 ack 미인정")
    chk(post_inject_ack(lt, "cso", elapsed=5, t_inject=1100.0) is False, "주입전 래치를 ack 오인정")
    chk(post_inject_ack(lt, "cso", elapsed=5) is False, "t_inject 미전달인데 래치로 ack 오인정")

    # ─────────── W4 · G24: 1차 그레이스풀 단계 유효성(H-WIN-10) ───────────
    # 플랫폼 술어가 kill 인자 형상과 **일치**하는지 — Windows 에서 무 /F 는 콘솔 프로세스에
    # 무동작이므로 '지원 안 함'으로 선언돼야 하고(그러면 회수는 강제 단계로 직행한다),
    # unix 에서는 SIGTERM 이 실효라 '지원'으로 선언돼야 한다(구 동작 보존).
    chk(GRACEFUL_KILL_SUPPORTED == (os.name != "nt"), "그레이스풀 지원 술어가 플랫폼과 불일치")
    chk(bool(GRACEFUL_KILL_NOOP_REASON) and "강제" in GRACEFUL_KILL_NOOP_REASON,
        "무효 사유 문구가 강제 단계 직행을 명시하지 않는다(조용한 생략 금지)")
    _src_bn = open(os.path.abspath(__file__), encoding="utf-8").read()
    chk("if GRACEFUL_KILL_SUPPORTED:" in _src_bn,
        "회수 경로가 그레이스풀 지원 술어로 분기하지 않는다(G24 미수리)")

    if fails:
        print("self-test FAIL:")
        for f in fails:
            print("  ✗ " + f)
        return 1
    print("self-test OK — %d 케이스 통과(상태계약 분리·basename매칭·확장자정규화·회수판정4분기·"
          "claim-role·엄격ack·F4·무구독폴백슬롯 + W2: 래치 단방향·liveness 3등급+판정불가·"
          "Unknown 이원·role_family·배달 3분기 + W4: G24 그레이스풀 유효성 3"
          " + U-10: gate_pending 제4 등급 4상표·파괴게이트 생존측·롤백 킬스위치 19)"
          % (7 + 10 + 6 + 4 + 4 + 4 + 4 + 41 + 3 + 19))
    return 0


# ─────────────────── 메인 ───────────────────
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--role")
    ap.add_argument("--agent")
    ap.add_argument("--cwd", default=None)
    # ★예산 단일 소스(B9) — 기본값 하드코딩 금지. javis_budget leaf 가 SOT(감액 clamp 포함).
    ap.add_argument("--idle", type=float, default=float(budget("BOOT_NODE_IDLE_SETTLE_S", 4)),
                    help="주입 전 요구 idle_secs 안착치")
    ap.add_argument("--timeout", type=float, default=float(budget("BOOT_NODE_TOTAL_S", 90)),
                    help="전체 타임아웃(초) — 하위 서브프로세스에 데드라인 전파됨")
    ap.add_argument("--reclaim", action="store_true", help="막힌(죽은) 미각성 surface 결정론 회수")
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--reap-orphans", action="store_true",
                    help="역할 없이 남은 빈 에이전트 좌석 회수(D1 #4 · CYS_SOCKET 부서 · 결과 JSON 1줄)")
    a = ap.parse_args()

    if getattr(a, "self_test", False):
        return self_test()
    if getattr(a, "reap_orphans", False):
        print(json.dumps(reap_orphan_seats(socket=os.environ.get("CYS_SOCKET")), ensure_ascii=False))
        return 0
    if not a.role:
        print("error: --role 필수(또는 --self-test)")
        return 2

    log = []
    def emit(stage, msg):
        log.append({"stage": stage, "msg": msg})
        if not a.json:
            print("[boot-node:%s] %s" % (stage, msg))

    awaken = {}

    def done(result, reason, surface=None, code=0):
        if a.json:
            out = {"role": a.role, "result": result, "reason": reason,
                   "surface": surface, "log": log}
            if awaken:
                out["awaken"] = awaken.get("awaken")
            print(json.dumps(out, ensure_ascii=False))
        return code

    status = cys_status()
    if status is None:
        emit("fatal", "cys status 수집 실패 — 데몬 미가동? `cys ping` 확인")
        return done("fatal", "daemon_down", code=2)

    if a.reclaim:
        return reclaim(a.role, emit)

    if not a.agent:
        print("error: 기동에는 --agent 필수")
        return 2

    t0 = time.time()
    def remaining():
        return a.timeout - (time.time() - t0)

    # ★데드라인 전파(B9 CS-5④ · 내부 감액 0): leaf 상한과 남은 데드라인의 **작은 쪽**을 쓴다.
    #   종전에는 LAUNCH 서브프로세스가 80s 를 데드라인과 무관하게 태워 내부 최악치가 외부 상한
    #   (_boot_one_node 130s)을 넘었다(B9 역전 2/3). leaf 는 그대로 두고 유계화만 한다.
    def deadline_capped(leaf_secs, floor=2.0):
        return max(floor, min(float(leaf_secs), max(floor, remaining())))

    def heartbeat(stage, msg):
        """침묵 창 상쇄(B9 방향 ③) — 진행 하트비트는 stderr 전용(verdict 채널 무오염)."""
        sys.stderr.write("[boot-node:%s] %s (남은 예산 %.0fs)\n" % (stage, msg, max(0.0, remaining())))
        sys.stderr.flush()

    # 1) PRE-CHECK — 이미 각성?(awake_ready=프로세스 제외)
    ready, why = awake_ready(status, a.role)
    if ready:
        row = role_surface_row(a.role)
        emit("precheck", "이미 각성 — %s (%s). 재기동 생략." % (row["surface_ref"] if row else "?", why))
        return done("already_up", why, row["surface_ref"] if row else None)

    # ★v115-dept A2 ⓑ: --cwd 미지정이면 부서 레지스트리 폴더가 기본(본부·미등록 = None = 종전 동작).
    #   부서 데몬 기본 cwd 는 홈이라, 지정 없이 띄운 부서 좌석이 홈 cwd 로 굳었다(904 §5-②).
    if not a.cwd:
        a.cwd = dept_registry_cwd()
        if a.cwd:
            emit("cwd", "--cwd 미지정 → 부서 레지스트리 폴더 %s" % a.cwd)

    # 2) LAUNCH — role 보유 surface 가 없을 때만(F2: 허위 실패보고 무시·재조회)
    row = role_surface_row(a.role)
    launched_at = None
    # ★v115-dept A2 ⓐ·B8: 좌석이 있으나 **비어 있으면**(자손 0) 입양-주입하지 않는다 — 빈 셸에
    #   각성문을 넣으면 claude 가 없어 큐만 쌓인다(904 교육부 7건). 처분은 empty_seat_action 한 곳.
    takeover, old_ref, act = False, None, None
    if row is not None:
        # ★v115r3-d7(D7⑴): 방금 생긴 좌석의 "unknown" 을 처분 판정에 넣지 않는다 — 워치독이 채운 뒤 판정.
        status, why_s = settle_unknown_seat(
            status, a.role, lambda: cys_status(),
            max_wait_s=min(2.0 * SEAT_WATCHDOG_TICK_S, max(0.0, remaining())))
        if why_s:
            emit("seat", "%s %s" % (row["surface_ref"], why_s))
            # agy 1R #1: 기다리는 동안 좌석이 교체될 수 있다 — 처분(act)을 잰 스냅샷과 같은 좌석을
            #   대상으로 삼는다(옛 row 로 회수·승계하면 죽은 좌석을 겨누고 새 빈 좌석은 남는다).
            row = status_surface(status, a.role)
        act = empty_seat_action(status, a.role)
        if act == "hold-grace":
            emit("seat", "%s 빈 좌석이 부팅 유예(%.0fs) 안 — 재기동·회수 보류" % (row["surface_ref"], seat_boot_grace_s()))
            return done("seat_in_grace", "empty_seat_boot_grace", row["surface_ref"], code=1)
        if act in ("takeover", "reap-launch"):
            old_ref = row["surface_ref"]
            # ★v116-pack(master#5c9ceb39 ⑶): 데몬 seat 는 뿌리 pid 의 자손만 센다 — 뿌리가 claude 자신인 좌석
            #   (`new-surface --cmd claude`)은 산 채로 "empty" 로 보인다. 승계(뒤이어 옛 좌석 회수)·회수 전에
            #   커널에 직접 묻는다: 뿌리 = 셸 ∧ 자식 0 이 아니면(판정 불가 포함 · 윈도 제외) 좌석 보존.
            old_pid = _pid_for_surface_ref(old_ref)
            why_root = seat_root_block(old_pid)
            if why_root:
                emit("seat", "%s 빈 좌석 판정 보류(seat.kept:%s) — 뿌리 프로세스가 빈 셸이 아니다 · 승계·회수 0"
                     % (old_ref, why_root))
                if _seat_kept_first(old_ref, why_root):
                    _seat_event(a.role, old_ref, "seat.kept:" + why_root, a.cwd)
                return done("seat_kept_" + why_root, why_root, old_ref, code=1)
            if act == "reap-launch":
                # ★v115-review 발견 1: 워커 등 비특권 역할은 데몬 승계(큐 이관)가 없다(surface.create 의
                #   takeover_empty_seat 는 master|cso 한정) — 큐가 남았거나 못 쟀으면 회수·기동 모두 보류.
                why_q = _seat_queue_block(old_ref)
                if why_q:
                    emit("seat", "%s 빈 좌석 보존(seat.kept:%s) — 회수하면 보류 지시가 사라진다 · 다음 심박 재판정"
                         % (old_ref, why_q))
                    if _seat_kept_first(old_ref, why_q.split("(", 1)[0]):   # 좌석·사유 종류당 이벤트 1회
                        _seat_event(a.role, old_ref, "seat.kept:" + why_q, a.cwd)
                    return done("seat_kept_" + why_q.split("(", 1)[0], why_q, old_ref, code=1)
                # ★발견 2: 첫 스냅샷 뒤 수 초가 흘렀다 — reap 직전 신선 재조회로 다시 판정(사람이 그 셸에서
                #   claude 를 띄웠으면 산 에이전트를 죽인다 · _reclaim_verdict 의 fresh_st 규율과 같다).
                act2 = empty_seat_action(cys_status() or {}, a.role)
                if act2 != "reap-launch":
                    emit("seat", "%s 재조회 판정 %s — 회수 취소(seat.kept:recheck_%s)" % (old_ref, act2, act2))
                    if _seat_kept_first(old_ref, "recheck_%s" % act2):
                        _seat_event(a.role, old_ref, "seat.kept:recheck_%s" % act2, a.cwd)
                    return done("seat_kept_recheck", "recheck_%s" % act2, old_ref, code=1)
                why_saved = _saved_list_block(a.role, a.agent, a.cwd)
                if why_saved:
                    emit("seat", "%s 회수 보류 — 저장 대화를 지키려고 멈춤(회수·새 대화 0): %s" % (old_ref, why_saved))
                    return done("resume_held", why_saved, old_ref, code=EXIT_RESUME_HELD)
                rc_r, _, _ = run(["cys", "close-surface", old_ref, "--reap"], timeout=12)
                _seat_kept_first(old_ref, None, clear=True)   # 보존 래치 해제(같은 번호 재사용 대비)
                emit("seat", "%s 빈 좌석 회수(reap rc=%d · 큐 0) → 새 좌석 기동" % (old_ref, rc_r))
            else:
                emit("seat", "%s 빈 좌석 → launch-agent 승계 기동(takeover_empty_seat)" % old_ref)
            _seat_event(a.role, old_ref, act, a.cwd)
            row = None
            takeover = True
    if row is None:
        launched_at = time.time()
        # ★v115r5-t1 T3: 저장된 대화가 있으면 이어서 기동(--resume-saved · 없거나 못 이으면 cys 가 새 대화 ·
        #   저장 목록을 못 읽으면 rc 93 으로 멈춤 — 조각 1).
        #   종전엔 핀 없이 새 대화로 떠서 ↻ 뒤 승계 좌석(부서장)의 대화가 끊겼다(VM r3 · phoenix fork).
        cmd = ["cys", "launch-agent", "--role", a.role, "--agent", a.agent, "--resume-saved"]
        if a.cwd:
            cmd += ["--cwd", a.cwd]
        launch_cap = deadline_capped(budget("BOOT_NODE_LAUNCH_SUBPROC_S", 80))
        heartbeat("launch", "launch-agent 기동(상한 %.0fs)" % launch_cap)
        rc, _, err = run(cmd, timeout=launch_cap)
        # ★조각 1: 재시도는 clap 의 정확한 문구일 때만 — 새 cys 의 rc 2(프로필 불신 기동 중단)도 stderr 에 플래그 이름이
        #   들어 있어, 종전 조건이면 플래그를 빼고 다시 띄워 다른 계정·새 대화로 떴다.
        if rc == 2 and "unexpected argument '--resume-saved'" in (err or ""):
            # 플래그를 모르는 옛 cys(인자 해석 거부 · 좌석 생성 전) — 종전 기동 그대로 1회.
            emit("launch", "cys 가 --resume-saved 를 모름 — 종전 기동으로 재시도")
            rc, _, err = run([c for c in cmd if c != "--resume-saved"], timeout=launch_cap)
        lease_line = _lease_refusal_line(err) if rc in (92, EXIT_RESUME_HELD) else None
        if rc == 92 or lease_line is not None:
            # ★seatkeep-t1: 저장 대화를 다른 살아 있는 프로세스가 쓰는 중(92) · 생존 판정 불가(93 + 임대 거절 줄) — cys 가 좌석을
            #   만들기 전에 거절했다(좌석 0 · 주입 0). 재조회·플래그 빼고 재시도(새 대화)를 하지 않는다 — 같은 역할 둘을 세우는 길이다.
            #   끝 코드 = 조각 1 의 EXIT_RESUME_HELD(93 · 「저장 대화를 지키려고 멈춤」 · 호출자가 파괴적 회수로 올리지 않는 값).
            why = "session_writer_live" if rc == 92 else "session_liveness_unknown"
            emit("launch", "launch-agent rc=%d — 대화 임대 거절(%s) · 좌석 0 · 새 대화 폴백 0 · %s"
                 % (rc, why, lease_line or ((err or "").strip().splitlines() or [""])[-1]))
            return done("resume_refused", why, code=EXIT_RESUME_HELD)
        if rc == EXIT_RESUME_HELD:
            lines = [ln.strip() for ln in (err or "").splitlines() if ln.strip()]
            why = lines[-1][:200] if lines else "저장 대화 판정 보류"
            emit("launch", "launch-agent rc=93 — 저장 대화를 지키려고 멈춤(새 대화 0): %s" % why)
            return done("resume_held", why, code=EXIT_RESUME_HELD)
        emit("launch", "launch-agent rc=%d (실패 텍스트 무시·cys list 재조회)" % rc)
        for _ in range(3):
            time.sleep(2)
            row = role_surface_row(a.role)
            if row is not None:
                break
        if row is None:
            emit("fail", "launch 후에도 %s surface 생성 안 됨" % a.role)
            return done("no_surface", "launch_failed", code=1)
        if takeover and row["surface_ref"] == old_ref:
            # 승계가 거절돼(claim_denied 등) role 이 여전히 옛 빈 좌석에 있다 — 빈 셸에 주입하지 않는다.
            emit("fail", "%s 빈 좌석 승계 실패 — role 이 옛 좌석에 남음(빈 셸 주입 0)" % old_ref)
            return done("takeover_failed", "empty_seat_takeover_denied", old_ref, code=1)
        if takeover and act == "takeover":
            emit("seat", _reap_after_succession(a.role, old_ref, old_pid))
    else:
        emit("precheck", "%s 가 이미 role 보유(미각성) — 입양해 주입(재기동 안 함) · 판정 seat=%s"
             % (row["surface_ref"], seat_state(status, a.role)))
    surface = row["surface_ref"]
    pid = row.get("pid") or _pid_for_surface_ref(surface)
    seat_inject = partial(inject, surface=surface)

    def same_seat(s, until):
        # status 에는 pid 가 없다. 역할을 가진 현재 list 행까지 대조한다.
        listed, rows = cys_list_probe(timeout=min(12, max(0, until - time.time())))
        cur = next((r for r in rows if r["role"] == a.role and r["exited"] is False), None)
        if s and s.get("surface_ref") and s["surface_ref"] != surface: return False
        # 목록은 읽혔는데 이 역할을 쥔 자리가 없다 = 역할이 옮겨 갔다. 좌석 번호로 보내면 다른 역할의 창에 각성 글이 들어간다.
        if listed and rows and not cur: return False
        if not cur or (s and not s.get("surface_ref")): return None  # 못 쟀음 — 교체로 보지 않는다
        return cur["surface_ref"] == surface and (not pid or not cur["pid"] or cur["pid"] == pid)

    def verified(ack, again=False):
        if ack == "seat_changed":
            emit("verify", "좌석이 바뀜 — cys list 로 현재 좌석 확인 후 다시 실행하라.")
            return done("injected_unverified", ack, surface, code=1)
        emit("verify", "재주입 후 각성 확정" if again else "각성 확정 — 주입후 fresh set-status ack/awakened_at 래치")
        return done("awake", "post_reinject_ack" if again else "post_inject_ack", surface)

    # 2-1) AWAKEN — launch-agent 의 지침 붙여넣기가 제출됐는지 세션 jsonl 로 재고, 안 됐으면 Return.
    #   ★Return 은 이 런이 방금 띄운 새 프로세스에만(이전 대화 0 = 프롬프트 제안 원천 없음).
    #   입양 좌석은 이전 대화가 있을 수 있어 아래 종전 흐름(queued 주입·ack)에 맡긴다.
    if launched_at is not None and _awaken is not None:
        class SeatChanged(Exception):
            pass

        def _aw_run(args):
            # 직접 Return 과 거절 뒤 queued Return 모두 보내기 직전에 확인한다.
            if args[0] == "send-key" and same_seat({}, t0 + a.timeout) is False:
                raise SeatChanged
            rc, out, err = run(["cys"] + list(args), timeout=12)
            return rc, out + (err if rc else "")   # 실패면 까닭도 — 승인 창 거절을 읽어 되풀이하지 않는다(javis_awaken.default_runner 와 같게)
        srow = _awaken.surface_row(_aw_run, surface=surface) or {}
        aw_cwd = srow.get("cwd") or a.cwd
        if aw_cwd:
            try:
                awaken.update(_awaken.ensure_awake(
                    a.role, surface, aw_cwd, launched_at, _aw_run, pid=row.get("pid"),
                    may_return=True, socket=os.environ.get("CYS_SOCKET")))
            except SeatChanged:
                return verified("seat_changed")
            emit("awaken", _awaken.describe(awaken))
        else:
            emit("awaken", "좌석 cwd 해석 불가 — 각성 보장 루프 생략")

    # 3) POLL-IDLE — 시작 애니메이션이 가라앉을 때까지(F1 핵심). 폴링 중 각성되면 즉시 종료.
    settled = False
    while remaining() > 12:
        st = cys_status()
        if st:
            r2, why2 = awake_ready(st, a.role)
            if r2:
                if same_seat(status_surface(st, a.role) or {}, t0 + a.timeout) is False:
                    return verified("seat_changed")
                emit("poll", "폴링 중 각성 감지 — %s" % why2)
                return done("awake", why2, surface)
            srow = status_surface(st, a.role)
            idle = srow.get("idle_secs") if srow else None
            if isinstance(idle, (int, float)) and idle >= a.idle:
                settled = True
                emit("poll", "%s idle=%ss 안착 — 주입" % (surface, int(idle)))
                break
        time.sleep(2)
    if not settled:
        emit("poll", "idle 안착 대기 타임아웃 직전 — 일단 주입 시도")

    # 4) INJECT — 주입 직전 시각 기록(post-injection ack 기준)·queued 단일경로
    msg = awaken_message(a.role)
    marker = msg[:40]            # queue preview(80자 절단)와 대조할 식별 조각
    # 조회가 한 번 실패한 것으로 각성을 포기하지 않는다(보내는 곳은 좌석 번호로 고정).
    if same_seat({}, t0 + a.timeout) is False: return verified("seat_changed")
    t_inject = time.time()
    ok, why3 = seat_inject(a.role, msg)
    emit("inject", why3)
    if not ok:
        return done("inject_failed", why3, surface, code=1)

    # 5) VERIFY — t_inject 이후의 fresh set-status ack 또는 awakened_at 래치만 성공
    #    (프로세스·agent_alive 단독 불인정 — 부트 성공의 계약은 ack 다)
    deadline = t0 + a.timeout
    grace = float(budget("BOOT_NODE_INJECT_TIMEOUT_S", 12))
    interval = 3

    def probe_ack(deadline_at, retry=False):
        def probe(cmd, timeout):
            return run(cmd, timeout=min(timeout, max(0, deadline_at - time.time())))

        st = cys_status(probe)
        if not isinstance(st, dict) or not (s := status_surface(st, a.role)):
            return None
        ack = post_inject_ack(st, a.role, time.time() - t_inject, t_inject=t_inject)
        if ack or retry or s.get("surface_ref", surface) != surface:
            same = same_seat(s, deadline_at)
            if same is not True: return "seat_changed" if same is False else None
        return ack

    def poll_ack(deadline_at):
        while time.time() < deadline_at:
            if ack := probe_ack(deadline_at): return ack
            time.sleep(min(interval, max(0, deadline_at - time.time())))
        return False

    # 전체 상한 안에 재확인 창과 배달 조회용 한 틱을 남긴다. 짧은 런은 첫 ack 우선.
    retry_at = deadline - min(grace + interval, max(0, remaining()) / 2)
    if ack := poll_ack(retry_at): return verified(ack)

    # ── B11: 타임아웃을 '유실'로 뭉개지 않는다 — 배달 3분기로 처방을 가른다 ──
    #   ★맹목 재전송 금지: 종전 처방("재전송")은 pending(아직 큐에 있음)에도 재전송해
    #     wakeup 홍수를 재생산했다. 재주입은 **delivered_no_ack 에서만·멱등 가드 1회**다.
    # 느린 배달 조회도 마지막 상태 확인 한 틱은 남긴다.
    queue_budget = min(8, remaining() - interval)
    previews = queue_previews(surface, timeout=queue_budget) if queue_budget > 0 else None
    if previews is None or remaining() <= interval:
        if ack := poll_ack(deadline): return verified(ack)
        return done("injected_unverified", "ack_timeout", surface, code=1)
    _, rows = cys_list_probe(timeout=min(12, remaining() - interval))
    row = None
    for r in rows:
        if r["surface_ref"] == surface:
            row = r
            break
    kind, why4 = classify_delivery(previews, row, marker)
    if previews and kind == DELIVERY_DELIVERED_NO_ACK:
        why4 = "큐에 다른 항목 잔존 — 재전송 보류"
    emit("verify", "ack 미확인 → 배달 분기=%s (%s)" % (kind, why4))
    # 배달 조회 중 들어온 첫 ack 도 재전송 직전에 확인한다. 미측정은 재전송 근거가 아니다.
    retry = False
    if kind == DELIVERY_DELIVERED_NO_ACK and not previews and remaining() > grace:
        if ack := probe_ack(deadline - grace, retry=True):
            return verified(ack)
        retry = ack is False and remaining() >= grace
    if not retry:
        if ack := poll_ack(deadline): return verified(ack)
        if kind == DELIVERY_DELIVERED_NO_ACK:
            return done("injected_unverified", "delivered_no_ack", surface, code=1)
    if kind == DELIVERY_PENDING:
        # 큐가 살아 있으므로 배달은 아직 일어날 수 있다 — 실패로 보고하되 재전송은 하지 않는다.
        return done("injected_unverified", "queue_pending", surface, code=1)
    if kind == DELIVERY_DROPPED:
        return done("injected_unverified", "delivery_dropped", surface, code=1)
    # delivered_no_ack — 멱등 가드 1회 재주입 후 짧은 재확인, 그 뒤 증거 동봉 실패 승격.
    #   멱등 가드: 이 런에서 단 한 번(재귀·루프 없음).
    heartbeat("reinject", "배달됨·ack 부재 — 멱등 1회 재주입")
    ok2, why5 = seat_inject(a.role, msg, attempts=1)
    emit("reinject", "%s(멱등 1회 — 추가 재전송 없음)" % why5)
    # 배달 조회에서 아낀 시간도 돌려준다. 재주입 실패 때도 첫 주입의 늦은 ack 는 유효하다.
    if ack := poll_ack(deadline): return verified(ack, ok2)
    emit("verify", "타임아웃 — 배달됨·ack 미확인(증거: 큐 %d건·좌석 %s·read-screen 점검 권장)"
         % (len(previews), surface))
    return done("injected_unverified", "delivered_no_ack", surface, code=1)


if __name__ == "__main__":
    sys.exit(main())
