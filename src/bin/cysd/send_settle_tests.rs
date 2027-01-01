//! ★(0.14.42 · S21-SETTLE) 직접 `cys send` 의 **제출 정착** — RPC 수준 회귀 핀.
//!
//! 【무엇을 고정하나】 기계 제출 CR(`send-key Return` → writer `SubmitAfterGap`)이 writer 에 넘어간 뒤 실제로 쓰이기
//! 전(최소 간격 150ms)이나 쓰인 직후(분리 창)에 에이전트 좌석으로 들어온 다음 직접 본문은 **writer FIFO 에서 그 CR
//! 바로 뒤에 붙어** `\r`+본문 한 덩이로 읽힌다 — 실 claude 는 그 덩이를 붙여넣기로 읽어 CR 을 줄바꿈으로 바꾸고
//! 두 본문을 한 초안으로 병합한다(4cf1490a 실 claude T13 · 조용한 유실). v0.14.41 의 S21 N=8 직접 수락 84/88 이
//! 바로 이 붙음(같은 read 조각에 `\rM|…`)으로 만든 수치였고, 0.14.42 A2 가 맨 CR 적체를 없애자 그 착시가 사라져
//! 직접 수락이 절반으로 줄었다(S21 13.2%). 여기 핀은 그 둘을 한 번에 닫는 규칙이다:
//!   ① **분리 보류** — 진행 중인 기계 제출 CR 이 있거나 방금 쓴 CR 의 분리 창 안이면 Text 본문을 받지 않는다
//!      (쓰기 0 · 사유 `submit_settling` · 정착 증명 ` [settle:<ms>]`).
//!   ② **정착 증명** — 이미 나던 D-12 거부(계수·화면 점유)라도 원인이 진행 중인 기계 제출이면 증명을 붙인다 →
//!      신 CLI 는 예산 안에서 다시 보낸다(큐 10초 간격으로 밀려나지 않는다). 사람 초안·모달에는 붙이지 않는다.
//! 【범위】 에이전트 좌석(agent_meta) · 유닉스 · 킬 스위치(`CYS_SEND_SETTLE=0` · `<state_dir>/send-settle-off`) 꺼짐일
//! 때만. 셸 좌석·윈도우·끔 상태는 종전 바이트 그대로다(아래 음성 대조).
//!
//! 관측 축은 return_absorb_tests 와 같다: 핸들러가 PTY 쓰기를 writer 에 넘기면 `apply_pending_input` 이 **반드시**
//! 변이 세대(`input_gen`)를 올린다 — "세대 불변" = "이 요청은 아무것도 쓰지 않았다". 이 파일의 행동 검체는 **기존
//! 공개 API 만** 쓴다(dispatch · create_surface · caller_cache · agent_meta) — 구현 전에도 컴파일되어 RED 를 실제로
//! 관측할 수 있게 하기 위함이다.
#![cfg(test)]

use crate::handlers::{dispatch, Reply};
use crate::state::{Daemon, Surface};
use cys::Request;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, Instant};

struct Fx {
    daemon: Arc<Daemon>,
    dir: std::path::PathBuf,
    /// ★(R3C-1) 보류 기록 시계의 가상 경과 — 재제출 틱에 `Instant::now() + 이 값`을 싣는다(큰 `Instant` 뺄셈 없이 분·시간
    /// 경과를 모사 · 부팅 직후 CI 에서도 underflow 패닉 없음).
    vclock: std::cell::Cell<Duration>,
    _g: MutexGuard<'static, ()>,
}

impl Drop for Fx {
    fn drop(&mut self) {
        for s in self.daemon.surfaces.lock().unwrap().values() {
            let mut child = s.child.lock().unwrap();
            let _ = child.kill();
            let _ = child.wait();
        }
        std::env::remove_var(cys::pack::ENV_PACK_DIR);
        std::env::remove_var("CYS_SEND_SETTLE");
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fx(tag: &str) -> Fx {
    // CYS_PACK_DIR·CYS_SEND_SETTLE 는 프로세스 전역이다 — handlers ACL 검체·governance 큐 검체와 **같은 락**.
    let g = crate::governance::PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::delivery::tests::isolate_state_dir_for_thread(tag);
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cys-settle-{tag}-{}-{}-{n}",
        std::process::id(),
        crate::state::now_epoch() as u64
    ));
    let _ = std::fs::create_dir_all(&dir);
    std::fs::write(dir.join("acl.json"), r#"{"default":"allow","rules":[]}"#).unwrap();
    std::env::set_var(cys::pack::ENV_PACK_DIR, &dir);
    std::env::remove_var("CYS_SEND_SETTLE");
    let daemon = Daemon::new(dir.join("cysd.sock"));
    Fx { daemon, dir, vclock: std::cell::Cell::new(Duration::ZERO), _g: g }
}

/// 좌석 1개 + 그 좌석으로 해석되는 synthetic 발신 pid(커널 peer pid 대역).
fn pane(fx: &Fx, role: &str, pid: u32) -> Arc<Surface> {
    let (cmd, prog, args) = crate::governance::test_long_child(cfg!(windows));
    let s = fx
        .daemon
        .create_surface(None, Some(cmd.into()), None, Some(role.into()), 24, 80)
        .expect("create surface");
    // ★w3-ci(1.1.8): 로그인 셸(`-lc`)이 프로파일을 도는 찰나는 뿌리 = 셸 · 자식 0 이라 빈 셸 가드(no_agent)가 먼저 답한다
    //   (run 37362054744 · 느린 프로파일 격리 재현 = 같은 단언·같은 줄). 이 좌석은 「실행 중인 명령」 모형이므로 명령이 뜰 때까지 기다린다.
    crate::governance::test_wait_seat_runs(&s, prog, args);
    fx.daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
    fx.daemon.caller_cache.lock().unwrap().insert(
        pid,
        crate::state::CallerCacheEntry::new(
            Some(s.id),
            crate::state::now_epoch(),
            None,
            fx.daemon.caller_gen.load(Ordering::Relaxed),
        ),
    );
    s
}

/// 에이전트 좌석(claude 어댑터 등록) — 정착 규칙의 적용 대상.
fn agent_pane(fx: &Fx, role: &str, pid: u32) -> Arc<Surface> {
    let s = pane(fx, role, pid);
    *s.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
    s
}

fn rpc(fx: &Fx, pid: Option<u32>, method: &str, params: Value) -> Value {
    let req = Request { id: json!(42), method: method.into(), params };
    let Reply::Single(resp) = dispatch(&fx.daemon, req, pid) else {
        panic!("expected single reply");
    };
    resp
}

/// (미러 계수, 사람 계수, 변이 세대) — 세대 불변 = 쓰기 0.
fn counts(s: &Arc<Surface>) -> (u64, u64, u64) {
    let human = s.pending_input.lock().unwrap().human;
    (s.pending_input_bytes.load(Ordering::Relaxed), human, s.input_gen.load(Ordering::Acquire))
}

fn qlen(s: &Arc<Surface>) -> usize {
    s.pending_queue.lock().unwrap().len()
}

fn direct(fx: &Fx, pid: Option<u32>, t: &Arc<Surface>, text: &str) -> Value {
    rpc(fx, pid, "surface.send_text", json!({
        "surface_id": t.id, "text": text, "queued": false, "quiet": true,
    }))
}

/// 신 CLI 의 단일 `send-key Return` — `pair_return:true`.
fn pair_return(fx: &Fx, pid: Option<u32>, t: &Arc<Surface>) -> Value {
    rpc(fx, pid, "surface.send_key", json!({
        "surface_id": t.id, "key": "Return", "queued": false, "pair_return": true,
    }))
}

fn msg(resp: &Value) -> String {
    resp["error"]["message"].as_str().unwrap_or("").to_string()
}

/// 정착 증명 힌트(ms) — 거부 문구의 ` [settle:<ms>]`. 없으면 None(수기 파서 — lib 파서와 독립 대조).
fn settle_hint(resp: &Value) -> Option<u64> {
    let m = msg(resp);
    let i = m.rfind("[settle:")? + "[settle:".len();
    m[i..].split(']').next()?.parse().ok()
}

/// ★(TICKET=cysr-flaky-1226) 제출 CR 바로 앞에서 writer 를 세우는 걸쇠 — 「CR 이 아직 안 써졌다」 를 **사건**으로 붙든다.
/// 종전 F5·F9 는 CR 이 써진 **뒤** 80ms 안에 다음 본문이 닿기를 바랐다(시험 인계는 정착까지 기다리고 돌아온다) — 부하에서 그 사이(보류 기록
/// fsync · 좌석 판독)가 80ms 를 넘으면 제품은 규칙대로 받아 주고 시험만 붉었다. 걸쇠를 쥔 동안은 얼마나 늦어도 「진행 중」 이다.
#[derive(Default)]
struct CrLatch {
    open: std::sync::Mutex<bool>,
    cv: std::sync::Condvar,
    /// 참 = 첫 바이트 **앞**(writer 가 작업을 집은 뒤)에서도 선다 — 「넘겼지만 아직 아무것도 안 써졌다」.
    before_first_byte: bool,
}

impl crate::agent_write::Proof for CrLatch {
    fn admit(&self) -> Result<(), crate::receiver::ProofLoss> {
        if self.before_first_byte {
            self.wait();
        }
        Ok(())
    }
    fn recheck(&self, phase: crate::agent_write::Phase) -> Result<(), crate::receiver::ProofLoss> {
        if phase == crate::agent_write::Phase::Submit {
            self.wait();
        }
        Ok(())
    }
}

impl CrLatch {
    fn wait(&self) {
        let g = self.open.lock().unwrap();
        // 시한 = 시험이 도중에 죽어도 writer 스레드가 영영 서 있지 않게.
        drop(self.cv.wait_timeout_while(g, Duration::from_secs(60), |open| !*open).unwrap());
    }
    fn on(t: &Arc<Surface>) -> Arc<CrLatch> {
        Self::install(t, CrLatch::default())
    }
    fn install(t: &Arc<Surface>, l: CrLatch) -> Arc<CrLatch> {
        let l = Arc::new(l);
        *t.receiver_proof.lock().unwrap() = Some(l.clone());
        crate::agent_write::set_test_sync_settle(false); // 인계는 CR 을 기다리지 않고 돌아온다(제품과 같음)
        l
    }
    fn release(&self) {
        *self.open.lock().unwrap() = true;
        self.cv.notify_all();
    }
}

/// 방금 넘긴 CR 로 다시 찍는다(대기 수는 그대로) — 「진행 중」 신선도 상한(2초)에 시험의 늦음이 섞이지 않게.
fn restamp_handed(t: &Arc<Surface>) {
    t.inject_track.submit_handed();
    t.inject_track.submit_released();
}

fn last_denied(fx: &Fx) -> Option<Value> {
    fx.daemon.bus.tail(400).into_iter().filter(|e| e["name"] == "queue.draft_gate_denied").last()
}

const P: u32 = 996_600;

// ─────────────────────────── 적색→녹색 ───────────────────────────

/// ① 분리 보류: X 의 제출 CR 이 writer 에 넘어간 직후(150ms 최소 간격 안) Y 의 본문은 받지 않는다 — 쓰기 0 ·
/// 큐 적재 0 · 사유 submit_settling · 정착 증명 힌트. CR 이 쓰이고 분리 창이 지나면 같은 본문이 직접 통과한다.
/// 종전(0.14.42 A2 트리): 셸 화면 축이 Unknown 이라 Y 가 곧바로 통과해 writer FIFO 에서 X 의 대기 CR 바로 뒤에 붙었다.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn settle_hold_denies_text_while_submit_cr_inflight_then_admits() {
    let fx = fx("hold");
    let t = agent_pane(&fx, "worker-1", P);
    let _x = pane(&fx, "worker-2", P + 1);
    let _y = pane(&fx, "worker-3", P + 2);
    let cr = CrLatch::on(&t);
    assert_eq!(direct(&fx, Some(P + 1), &t, "M|x|AAA")["ok"], json!(true));
    let xr = pair_return(&fx, Some(P + 1), &t);
    assert_eq!(xr["result"]["sent"], json!(true), "X 자기 본문의 Return 은 종전처럼 쓴다: {xr}");
    let before = counts(&t);
    restamp_handed(&t);
    let y1 = direct(&fx, Some(P + 2), &t, "M|y|BBB");
    assert_eq!(y1["ok"], json!(false), "대기 CR 뒤에 본문을 붙이면 안 된다(붙음 = 실 claude 병합): {y1}");
    let m = msg(&y1);
    assert!(m.contains(cys::MSG_TYPING_GUARD), "구 CLI 도 --queued 로 1회 전환하는 문구 접두: {m}");
    assert!(m.contains("[draft_gate:submit_settling]"), "사유 태그: {m}");
    let h = settle_hint(&y1).expect("정착 증명 힌트");
    assert!((1..=1000).contains(&h), "힌트는 '곧 빈다'(≤1s): {h}");
    assert_eq!(counts(&t), before, "보류는 쓰기 0(세대 불변)");
    assert_eq!(qlen(&t), 0, "보류는 적재하지 않는다(재시도는 CLI 몫)");
    let ev = last_denied(&fx).expect("거부 이벤트");
    assert_eq!(ev["payload"]["reason"], json!("submit_settling"), "{ev}");
    assert_eq!(ev["payload"]["kind"], json!("text"), "{ev}");
    assert!(ev["payload"]["settle_ms"].is_u64(), "증명 힌트는 이벤트에도(가산 키): {ev}");

    // CLI 정착 재시도 흉내 — 힌트만큼 쉬고 다시 보낸다(쓰기 0 이 확정된 명시 거부라 중복 주입 없음).
    let released = Instant::now();
    cr.release();
    let mut last = direct(&fx, Some(P + 2), &t, "M|y|BBB"); // 쉬지 않고 곧바로 — 분리 창을 안 지키면 여기서 통과한다
    let deadline = Instant::now() + Duration::from_secs(20);
    while last["ok"] != json!(true) && Instant::now() < deadline {
        let hint = settle_hint(&last).expect("재시도 대상 거부는 전부 증명이 있어야 한다");
        std::thread::sleep(Duration::from_millis(hint.clamp(5, 300)));
        last = direct(&fx, Some(P + 2), &t, "M|y|BBB");
    }
    assert_eq!(last["ok"], json!(true), "CR 이 쓰이고 분리 창이 지나면 직접 통과: {last}");
    let el = released.elapsed();
    assert!(el >= Duration::from_millis(80), "Y 본문은 X 의 CR(걸쇠를 푼 뒤) + 분리 창(80ms) 뒤에만 넘어간다: {el:?}");
    assert_eq!(qlen(&t), 0, "재시도 성공은 큐를 쓰지 않는다");
}

/// ② 정착 증명(계수 축): X 의 새 기계 본문이 짝 Return 을 기다리는 중(발신자 검증 · 사람 바이트 0)이면 Y 의
/// pending_input 거부에 증명을 붙인다 — CLI 가 곧바로 큐(10초 간격)로 밀려나지 않고 짝 Return 뒤를 기다린다.
/// 종전: 증명 없음 → 곧바로 `--queued`.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn settle_proof_on_pending_machine_body_awaiting_its_return() {
    let fx = fx("pair-proof");
    let t = agent_pane(&fx, "worker-1", P + 10);
    let _x = pane(&fx, "worker-2", P + 11);
    let _y = pane(&fx, "worker-3", P + 12);
    x_body_left_in_composer(&fx, &t, P + 11, "M|x|AAA");
    let before = counts(&t);
    let y = direct(&fx, Some(P + 12), &t, "M|y|BBB");
    assert_eq!(y["ok"], json!(false), "{y}");
    assert!(msg(&y).contains("[draft_gate:pending_input]"), "사유는 종전 그대로: {y}");
    assert!(settle_hint(&y).is_some(), "짝 Return 을 기다리는 기계 본문 = 정착 증명: {y}");
    assert_eq!(counts(&t), before, "쓰기 0");
    let ev = last_denied(&fx).expect("거부 이벤트");
    assert!(ev["payload"]["settle_ms"].is_u64(), "{ev}");
}

/// ★(0.14.43 · C5) 정착 증명이 붙은 거부에는 유령 계수 처방(Ctrl-U)을 붙이지 않는다 — 증명 = 기계 제출이 진행 중이라 줄이 곧 빈다. 그 순간의
/// 빈 입력줄은 유령이 아니다(처방하면 곧 풀릴 줄에 사람이 Ctrl-U 를 누르게 된다). 증명 접미(`[settle:<ms>]`)는 여전히 문구 맨 끝이다.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn c5_settle_proof_denial_never_carries_the_ghost_prescription() {
    let fx = fx("c5-settle");
    let t = agent_pane(&fx, "worker-1", P + 50);
    let _x = pane(&fx, "worker-2", P + 51);
    let _y = pane(&fx, "worker-3", P + 52);
    x_body_left_in_composer(&fx, &t, P + 51, "M|x|AAA");
    // 짝 Return 이 오기 전 — 계수는 남아 있다. 에코가 닿은 뒤 화면을 '빈 프롬프트' 로 칠하면 유령처럼 보이는 순간이다.
    // (PTY 에코가 화면에 닿을 때까지 유계로 기다린다 — 늦게 닿은 에코가 칠한 픽스처를 덮지 않게. 부하가 큰 전량 실행에서도 안정.)
    let echo_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < echo_deadline && !t.parser.lock().unwrap().screen().contents().contains("M|x|AAA") {
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    {
        let mut p = t.parser.lock().unwrap();
        p.process(b"\x1b[2J\x1b[H");
        p.process("❯ ".as_bytes());
    }
    assert_eq!(
        crate::governance::seat_input_line_visibility(&t).0,
        Some(false),
        "전제: 입력줄이 비어 보인다(증명이 없었다면 유령 처방 대상)"
    );
    assert!(counts(&t).0 > 0, "전제: 계수가 남아 있다");
    let y = direct(&fx, Some(P + 52), &t, "M|y|BBB");
    assert_eq!(y["ok"], json!(false), "{y}");
    let m = msg(&y);
    let h = settle_hint(&y).expect("전제: 정착 증명이 붙은 거부");
    assert!(m.contains("[draft_gate:pending_input]"), "{m}");
    assert!(!m.contains("Ctrl-U") && !m.contains("유령"), "증명이 붙은 거부에는 유령 처방이 없다: {m}");
    assert!(m.ends_with(&cys::send_settle_suffix(h)), "증명 접미가 여전히 맨 끝: {m}");
    let ev = last_denied(&fx).expect("거부 이벤트");
    assert!(ev["payload"]["draft_visible"].is_null() && ev["payload"]["remedy_code"].is_null(), "{ev}");
    assert!(ev["payload"]["settle_ms"].is_u64(), "{ev}");
}

// ─────────────────────────── 음성 대조(치명 방향) ───────────────────────────

/// 사람 초안 앞에서는 증명이 없다 — 재시도 0회로 곧바로 큐(종전 바이트 · 이벤트 페이로드 불변).
#[test]
fn no_settle_proof_on_human_draft() {
    let fx = fx("human");
    let t = agent_pane(&fx, "worker-1", P + 20);
    let _y = pane(&fx, "worker-3", P + 22);
    let r = rpc(&fx, Some(P + 20), "surface.send_text", json!({
        "surface_id": t.id, "text": "abc", "human": true, "quiet": true,
    }));
    assert_eq!(r["ok"], json!(true));
    *t.last_human_input.lock().unwrap() = None; // 타이핑 가드 창 밖 — D-12 계수 축만 남긴다
    let y = direct(&fx, Some(P + 22), &t, "M|y|BBB");
    assert_eq!(y["ok"], json!(false), "{y}");
    assert!(msg(&y).contains("[draft_gate:pending_input]"), "{y}");
    assert_eq!(settle_hint(&y), None, "사람 초안에는 정착 증명을 붙이지 않는다: {y}");
    let ev = last_denied(&fx).expect("거부 이벤트");
    assert!(ev["payload"].get("settle_ms").is_none(), "증명 없는 거부의 페이로드는 종전 그대로: {ev}");
}

/// 셸 좌석(agent_meta 없음)은 무변경 — 셸은 `\r`+다음 명령 한 덩이를 줄 단위로 읽으므로 분리가 필요 없다.
#[test]
fn shell_seat_unchanged_no_hold() {
    let fx = fx("shell");
    let t = pane(&fx, "worker-1", P + 30);
    let _x = pane(&fx, "worker-2", P + 31);
    let _y = pane(&fx, "worker-3", P + 32);
    assert_eq!(direct(&fx, Some(P + 31), &t, "echo a")["ok"], json!(true));
    assert_eq!(pair_return(&fx, Some(P + 31), &t)["result"]["sent"], json!(true));
    let y = direct(&fx, Some(P + 32), &t, "echo b");
    assert_eq!(y["ok"], json!(true), "셸 좌석은 종전처럼 곧바로 통과: {y}");
}

/// 킬 스위치(env) — `CYS_SEND_SETTLE=0` 이면 종전 동작(보류·증명 0).
#[test]
fn kill_switch_env_restores_previous_behavior() {
    let fx = fx("kill-env");
    std::env::set_var("CYS_SEND_SETTLE", "0");
    let t = agent_pane(&fx, "worker-1", P + 40);
    let _x = pane(&fx, "worker-2", P + 41);
    let _y = pane(&fx, "worker-3", P + 42);
    assert_eq!(direct(&fx, Some(P + 41), &t, "M|x|AAA")["ok"], json!(true));
    let yp = direct(&fx, Some(P + 42), &t, "M|y|BBB");
    assert_eq!(settle_hint(&yp), None, "끔이면 증명 0: {yp}");
    assert_eq!(pair_return(&fx, Some(P + 41), &t)["result"]["sent"], json!(true));
    let y = direct(&fx, Some(P + 42), &t, "M|y|BBB");
    assert_eq!(y["ok"], json!(true), "끔이면 보류 0(종전): {y}");
}

/// 킬 스위치(센티널) — 데몬 상태 디렉터리의 `send-settle-off` 가 있으면 재기동 없이 종전 동작.
#[test]
fn kill_switch_sentinel_restores_previous_behavior() {
    let fx = fx("kill-file");
    let sdir = crate::state::state_dir(&fx.daemon.socket_path);
    std::fs::create_dir_all(&sdir).unwrap();
    std::fs::write(sdir.join("send-settle-off"), b"").unwrap();
    let t = agent_pane(&fx, "worker-1", P + 50);
    let _x = pane(&fx, "worker-2", P + 51);
    let _y = pane(&fx, "worker-3", P + 52);
    assert_eq!(direct(&fx, Some(P + 51), &t, "M|x|AAA")["ok"], json!(true));
    assert_eq!(pair_return(&fx, Some(P + 51), &t)["result"]["sent"], json!(true));
    let y = direct(&fx, Some(P + 52), &t, "M|y|BBB");
    let _ = std::fs::remove_file(sdir.join("send-settle-off"));
    assert_eq!(y["ok"], json!(true), "센티널이면 보류 0(종전): {y}");
}

/// 권위 경로(clear_first)·사람 키 경로는 보류 대상이 아니다 — cycle-agent `/clear`(② 무clear)·오너 타이핑 무변경.
#[test]
fn clear_first_and_human_keys_are_not_held() {
    let fx = fx("exempt");
    let t = agent_pane(&fx, "worker-1", P + 60);
    let _x = pane(&fx, "worker-2", P + 61);
    assert_eq!(direct(&fx, Some(P + 61), &t, "M|x|AAA")["ok"], json!(true));
    assert_eq!(pair_return(&fx, Some(P + 61), &t)["result"]["sent"], json!(true));
    // 사람 키(GUI term.onData 모양) — 게이트 밖(종전 그대로).
    // ★1.1.8 판정 갈림 H1 ⓐ(master 결정): GUI 는 pane 무귀속 호출자다 — 원작자 고정물은 좌석 자신의 pid(pane 귀속)로 보냈는데
    //   우리 규칙에서 pane 귀속 발신자의 `human:true` 는 사람이 아니다(위조 차단). 실제 GUI 모양(귀속 없음)으로 보낸다.
    let h = rpc(&fx, None, "surface.send_text", json!({
        "surface_id": t.id, "text": "q", "human": true, "quiet": true,
    }));
    assert_eq!(h["ok"], json!(true), "사람 키는 정착 보류 대상이 아니다: {h}");
    // clear_first(원자 Inject) — ClearFirst 팔은 정착 규칙 밖(사람 초안 판정만 종전대로).
    let c = rpc(&fx, Some(P + 61), "surface.send_text", json!({
        "surface_id": t.id, "text": "/clear", "clear_first": true, "quiet": true,
    }));
    assert!(!msg(&c).contains("submit_settling"), "clear_first 에 정착 보류 없음: {c}");
    assert_eq!(settle_hint(&c), None, "clear_first 에 정착 증명 없음: {c}");
}

// ─────────────────────────── writer 표식(판정의 재료) ───────────────────────────

/// writer 표식: send_key 제출 CR 을 넘기는 순간 '진행 중'(계수 1) → writer 가 최소 간격 뒤 CR 을 쓰면 계수 0 ·
/// 쓴 시각이 찍힌다. 비제출 키(Down)는 표식을 올리지 않는다.
#[test]
fn writer_marks_submit_cr_inflight_until_written() {
    let fx = fx("writer");
    // C5b: this specimen observes the window between hand-off and the written CR - no synchronous settle wait.
    crate::agent_write::set_test_sync_settle(false);
    let t = agent_pane(&fx, "worker-1", P + 70);
    let _x = pane(&fx, "worker-2", P + 71);
    let obs = || t.inject_track.submit_settle_obs(crate::state::settle_mono_ms(), 2000);
    assert_eq!(obs(), crate::state::SubmitSettleObs::default(), "빈 좌석은 표식 없음");
    // 비제출 키는 다른 좌석에서 본다(Down 의 ESC 바이트는 계수에 쌓여 뒤 직접 본문을 막는다 — 종전 규칙).
    let k = agent_pane(&fx, "worker-3", P + 72);
    let d = rpc(&fx, Some(P + 71), "surface.send_key", json!({"surface_id": k.id, "key": "Down"}));
    assert_eq!(d["ok"], json!(true), "{d}");
    let ko = k.inject_track.submit_settle_obs(crate::state::settle_mono_ms(), 2000);
    assert!(!ko.inflight && ko.pending == 0 && ko.since_written_ms.is_none(), "비제출 키는 제출 CR 이 아니다: {ko:?}");
    assert_eq!(direct(&fx, Some(P + 71), &t, "M|x|AAA")["ok"], json!(true));
    assert_eq!(pair_return(&fx, Some(P + 71), &t)["result"]["sent"], json!(true));
    let o = obs();
    assert!(o.inflight && o.pending == 1, "인계 직후 진행 중: {o:?}");
    let deadline = Instant::now() + Duration::from_secs(3);
    while obs().inflight && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let o = obs();
    assert!(!o.inflight && o.pending == 0, "writer 가 CR 을 쓰면 진행 중이 끝난다: {o:?}");
    assert!(o.since_written_ms.is_some(), "쓴 시각이 찍힌다: {o:?}");
}

/// 신선도 상한: 계수가 남아도(writer 가 PTY 닫힘으로 끝난 경우 등) 상한 뒤에는 '진행 중' 이 아니다 — 영구 보류 0.
#[test]
fn stale_inflight_marker_expires() {
    let track = crate::state::InjectTrack::default();
    track.submit_handed();
    let now = crate::state::settle_mono_ms();
    assert!(track.submit_settle_obs(now, 2000).inflight, "막 넘긴 CR 은 진행 중");
    let later = track.submit_settle_obs(now + 2001, 2000);
    assert!(!later.inflight && later.pending == 0, "상한 뒤에는 진행 중으로 보지 않는다: {later:?}");
    track.submit_hand_failed();
    track.submit_hand_failed(); // 0 아래로 내려가지 않는다
    assert_eq!(track.submit_settle_obs(now, 2000).pending, 0);
}

/// 정착 증명 거부 이벤트는 (좌석, 발신자)당 1초에 1건 — CLI 재시도가 이벤트 링을 채우지 않는다. 응답(증명 힌트)은
/// 매번 그대로다. 발신자가 다르면 따로 센다. 증명 없는 거부는 종전처럼 요청마다 1건(위 사람 초안 검체·d12 핀).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn settle_proven_denial_events_are_rate_limited_per_sender() {
    let fx = fx("evrate");
    let t = agent_pane(&fx, "worker-1", P + 80);
    let _x = pane(&fx, "worker-2", P + 81);
    let _y = pane(&fx, "worker-3", P + 82);
    let _z = pane(&fx, "worker-4", P + 83);
    x_body_left_in_composer(&fx, &t, P + 81, "M|x|AAA"); // 짝 Return 을 기다리는 기계 본문
    let n0 = fx.daemon.bus.tail(400).iter().filter(|e| e["name"] == "queue.draft_gate_denied").count();
    for _ in 0..5 {
        let y = direct(&fx, Some(P + 82), &t, "M|y|BBB");
        assert!(settle_hint(&y).is_some(), "응답은 매번 증명을 싣는다: {y}");
    }
    let z = direct(&fx, Some(P + 83), &t, "M|z|CCC");
    assert!(settle_hint(&z).is_some(), "{z}");
    let evs: Vec<Value> = fx.daemon.bus.tail(400).into_iter().filter(|e| e["name"] == "queue.draft_gate_denied").collect();
    assert_eq!(evs.len() - n0, 2, "Y 5회 → 1건 · Z 1회 → 1건: {evs:?}");
}

// ═══════════ ★(0.14.42 · 수정 2회차 FV1-1) kill-switch pause 와 정착 재시도 ═══════════
//
// 【무엇이 틀렸었나】 정착 증명은 pause 를 보지 않았다. pause 중 경쟁으로 거부된 발신도 증명을 받아 신 CLI 가 예산
// (기본 3s · 최대 10s) 안에서 **재시도로 좌석에 직접** 썼고, 뒤따른 짝 Return 이 그 본문을 제출했다(S93 5/5 ·
// pause 응답 뒤 309~490ms 기록). 수정 전(bc954dc2)에는 같은 거부가 곧바로 `--queued` 로 넘어가 pause 동안 동결됐다.
// 직접 send 첫 요청은 원래부터 pause 판정 대상이 아니다(pause 중 '보고' 허용 — 종전 그대로). 막는 것은 **경쟁으로
// 거부된 발신이 재시도로 pause 를 뚫는 창**뿐이다: ① pause 중 거부에는 증명을 붙이지 않는다(CLI 재시도 0회 → 종전 큐
// 전환) ② 증명을 받은 뒤 pause 가 걸린 재시도(`settle_retry:true`)는 줄이 비어 있어도 쓰지 않고 증명 없이 거부한다.

/// ① pause 중에는 어떤 거부에도 정착 증명이 없다 — 계수 축(짝 Return 을 기다리는 기계 본문)·분리 보류 둘 다.
/// 분리 보류 거부 자체(쓰기 0)는 유지한다. resume 뒤에는 증명이 돌아온다(영구화 0).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn fv1_paused_daemon_gives_no_settle_proof_but_keeps_hold() {
    let fx = fx("fv1-pause-proof");
    let t = agent_pane(&fx, "worker-1", P + 90);
    let _x = pane(&fx, "worker-2", P + 91);
    let _y = pane(&fx, "worker-3", P + 92);
    x_body_left_in_composer(&fx, &t, P + 91, "M|x|AAA"); // 짝 Return 을 기다리는 기계 본문
    fx.daemon.paused.store(true, Ordering::SeqCst);
    let before = counts(&t);
    let yp = direct(&fx, Some(P + 92), &t, "M|y|BBB");
    assert_eq!(yp["ok"], json!(false), "{yp}");
    assert!(msg(&yp).contains(cys::MSG_TYPING_GUARD), "CLI 가 --queued 로 1회 전환하는 문구 접두: {yp}");
    assert!(msg(&yp).contains("[draft_gate:pending_input]"), "사유는 종전 그대로: {yp}");
    assert_eq!(settle_hint(&yp), None, "pause 중 거부에 정착 증명이 붙었다 — CLI 가 재시도로 pause 를 뚫는다: {yp}");
    assert_eq!(cys::send_settle_hint_ms(&msg(&yp)), None, "lib 파서로도 증명 없음: {yp}");
    let ev = last_denied(&fx).expect("거부 이벤트");
    assert!(ev["payload"].get("settle_ms").is_none(), "pause 중 거부 이벤트에 증명 키가 없다: {ev}");
    assert_eq!(counts(&t), before, "쓰기 0");
    // 분리 보류 — X 의 짝 Return(send-key 는 pause 판정 대상이 아니다 · 종전 그대로) 직후 Y 는 여전히 보류(쓰기 0).
    assert_eq!(pair_return(&fx, Some(P + 91), &t)["result"]["sent"], json!(true));
    let before = counts(&t);
    let yh = direct(&fx, Some(P + 92), &t, "M|y|BBB");
    assert_eq!(yh["ok"], json!(false), "분리 보류는 pause 와 무관하게 유지(대기 CR 뒤에 붙이지 않는다): {yh}");
    assert!(msg(&yh).contains("[draft_gate:submit_settling]"), "{yh}");
    assert_eq!(settle_hint(&yh), None, "pause 중 보류 거부에도 증명 없음: {yh}");
    let ev = last_denied(&fx).expect("보류 이벤트");
    assert_eq!(ev["payload"]["reason"], json!("submit_settling"), "{ev}");
    assert!(ev["payload"].get("settle_ms").is_none(), "{ev}");
    assert_eq!(counts(&t), before, "보류는 쓰기 0");
    assert_eq!(qlen(&t), 0, "보류는 적재하지 않는다(큐 전환은 CLI 몫)");
    // resume 뒤 — 증명이 돌아온다(다음 짝 Return 대기 본문 위에서).
    fx.daemon.paused.store(false, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(400)); // X 의 CR 이 쓰이고 분리 창이 지난다
    x_body_left_in_composer(&fx, &t, P + 91, "M|x|CCC");
    let yr = direct(&fx, Some(P + 92), &t, "M|y|BBB");
    assert!(settle_hint(&yr).is_some(), "resume 뒤에는 증명이 돌아온다(pause 영구화 0): {yr}");
}

/// ② 증명을 받은 뒤 pause 가 걸린 **정착 재시도**(`settle_retry:true`)는 줄이 비어 있어도 쓰지 않는다 — 증명 없는
/// 타이핑 가드 거부(`[draft_gate:paused]`)라 CLI 는 종전처럼 `--queued` 로 1회 넘기고 본문은 pause 동안 동결된다.
/// 대조: pause 가 아니면 같은 재시도가 쓰이고, pause 중에도 **첫 요청**(재시도 아님)은 종전처럼 직접 쓰인다(보고 경로).
#[test]
fn fv1_settle_retry_refused_while_paused_even_on_free_line() {
    let fx = fx("fv1-pause-retry");
    let t = agent_pane(&fx, "worker-1", P + 100);
    let t2 = agent_pane(&fx, "worker-4", P + 103);
    let _y = pane(&fx, "worker-3", P + 102);
    let retry = |t: &Arc<Surface>| {
        rpc(&fx, Some(P + 102), "surface.send_text", json!({
            "surface_id": t.id, "text": "M|y|BBB", "queued": false, "quiet": true, "settle_retry": true,
        }))
    };
    fx.daemon.paused.store(true, Ordering::SeqCst);
    let before = counts(&t);
    let r = retry(&t);
    assert_eq!(r["ok"], json!(false), "pause 중 정착 재시도가 빈 줄에 직접 쓰였다(pause 를 뚫는다): {r}");
    let m = msg(&r);
    assert!(m.contains(cys::MSG_TYPING_GUARD), "CLI 의 --queued 1회 전환 문구 접두: {m}");
    assert!(m.contains("[draft_gate:paused]"), "사유 태그: {m}");
    assert_eq!(cys::send_settle_hint_ms(&m), None, "증명 없음 → 재시도 0회: {m}");
    assert_eq!(counts(&t), before, "쓰기 0(세대 불변)");
    assert_eq!(qlen(&t), 0, "적재 0(큐 전환은 CLI 몫)");
    let ev = last_denied(&fx).expect("거부 이벤트");
    assert_eq!(ev["payload"]["reason"], json!("paused"), "{ev}");
    assert!(ev["payload"].get("settle_ms").is_none(), "{ev}");
    // pause 중 첫 요청(재시도 아님)은 종전 그대로 직접 쓴다 — 직접 send 는 원래 pause 판정 대상이 아니다.
    let first = direct(&fx, Some(P + 102), &t2, "M|y|DDD");
    assert_eq!(first["ok"], json!(true), "pause 중 첫 직접 send(보고)는 종전처럼 통과: {first}");
    // 대조: resume 뒤 같은 재시도는 쓰인다.
    fx.daemon.paused.store(false, Ordering::SeqCst);
    let r2 = retry(&t);
    assert_eq!(r2["ok"], json!(true), "pause 가 아니면 재시도는 종전처럼 통과한다: {r2}");
    // C5b: an automatic body without its Return is now accepted and HELD (zero bytes until its Return binds it).
    assert_eq!(r2["result"]["held"], json!("awaiting_submit"), "{r2}");
    assert_eq!(counts(&t), before, "held: no byte written yet");
}

// ═══════════ ★(0.14.42 · 수정 2회차 F1) 제출 CR 보류 — 인계 뒤 뜬 질문·선택 창을 누르지 않는다 ═══════════
//
// 【무엇이 틀렸었나】 정착 재시도는 경쟁에서 진 본문을 앞 제출 CR 바로 뒤(≈80~120ms)에 직접 넣고, 그 짝 Return 의 CR 은
// writer 가 최소 간격(150ms) 뒤에 쓴다. 에이전트가 앞 제출에 반응해 그 사이에 권한 창을 띄우면 CR 이 '1. Yes' 를
// 누른다(S92 x=90~250ms 26/31 · 수정 전 0/31). Modal 판정은 Text 팔뿐이고, writer 의 SubmitAfterGap arm 은 간격을
// 잔 뒤 화면을 다시 보지 않고 CR 을 썼다. 1인 발신의 같은 창(F3 · 본문→CR 사이 창)도 같은 자리에서 열려 있었다.
// 【규칙】 writer 가 제출 CR 을 쓰기 **직전** 화면을 다시 본다 — 질문·선택 창이 전경이고 커서행이 우리 기계 본문으로
// 설명되지 않으면 그 CR 을 쓰지 않는다(이벤트 `queue.submit_withheld`). 승인 조작은 막지 않는다: 인계 시점에 이미 창이
// 보였고 줄 위에 우리 기계 본문이 없으면(= 보이는 창에 대한 Return · 선택지 조작 뒤 Return) 탐침을 걸지 않는다.

/// vt100 파서에 화면을 직접 먹인다(PTY 프로그램 무관) — governance 검체 `paint` 와 같은 규율.
fn paint(s: &Arc<Surface>, lines: &[&str], row: u16, col: u16) {
    let mut p = s.parser.lock().unwrap_or_else(|e| e.into_inner());
    p.process(b"\x1b[2J\x1b[H");
    for (i, l) in lines.iter().enumerate() {
        p.process(format!("\x1b[{};1H{}", i + 1, l).as_bytes());
    }
    p.process(format!("\x1b[{};{}H", row + 1, col + 1).as_bytes());
}

/// ★(0.14.52 · S-a C5b) An automatic body is now HELD until its Return binds it, then body + Return are ONE writer
/// job. The screen these specimens painted between `send` and `Return` (the body's echo, or a dialog that rose
/// after it) therefore exists only inside that job, between the body write and its Return: this seat proof paints
/// it when the writer reaches the Return phase - after the body, before the CR withhold probe looks.
struct PaintAtSubmit {
    seat: std::sync::Weak<Surface>,
    rows: Vec<String>,
    row: u16,
    col: u16,
}

impl crate::agent_write::Proof for PaintAtSubmit {
    fn admit(&self) -> Result<(), crate::receiver::ProofLoss> {
        Ok(())
    }
    fn recheck(&self, phase: crate::agent_write::Phase) -> Result<(), crate::receiver::ProofLoss> {
        if phase == crate::agent_write::Phase::Submit {
            if let Some(s) = self.seat.upgrade() {
                let lines: Vec<&str> = self.rows.iter().map(|r| r.as_str()).collect();
                paint(&s, &lines, self.row, self.col);
            }
        }
        Ok(())
    }
}

/// Install [`PaintAtSubmit`] on `t` (replaced by the next call; dropped with the seat).
fn paint_at_submit(t: &Arc<Surface>, lines: &[&str], row: u16, col: u16) {
    let p = PaintAtSubmit { seat: Arc::downgrade(t), rows: lines.iter().map(|l| l.to_string()).collect(), row, col };
    *t.receiver_proof.lock().unwrap() = Some(Arc::new(p));
}

/// X's body typed and left in the composer with its owner (premise of the S21 count-axis specimens). Since C5b a
/// direct body is held untyped, so this premise is built by the remaining production route: X's Return binds the
/// body and the job stops before the Return ([`crate::direct_agent_tests::bind_with_return_lost`]).
fn x_body_left_in_composer(fx: &Fx, t: &Arc<Surface>, pid: u32, body: &str) {
    let r = direct(fx, Some(pid), t, body);
    assert_eq!(r["result"]["held"], json!("awaiting_submit"), "{r}");
    crate::direct_agent_tests::bind_with_return_lost(&fx.daemon, t.id, Some(pid), None);
    assert!(counts(t).0 > 0, "premise: X's body is counted in the composer");
}

/// 가짜 에이전트·실 claude 권한 창 모양 — 커서는 `❯ 1. Yes` 행 끝.
const DIALOG: [&str; 4] = ["Do you want to proceed?", "❯ 1. Yes", "  2. No", "  Esc to cancel"];

fn settle_obs(t: &Arc<Surface>) -> crate::state::SubmitSettleObs {
    t.inject_track.submit_settle_obs(crate::state::settle_mono_ms(), 2000)
}

/// writer 가 인계된 제출 CR 요청을 소비할 때까지(최대 3s) — 소비 뒤 관측을 돌려준다.
fn wait_submit_consumed(t: &Arc<Surface>) -> crate::state::SubmitSettleObs {
    let deadline = Instant::now() + Duration::from_secs(3);
    while settle_obs(t).inflight && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    settle_obs(t)
}

fn withheld(fx: &Fx) -> Vec<Value> {
    fx.daemon.bus.tail(400).into_iter().filter(|e| e["name"] == "queue.submit_withheld").collect()
}

/// 로그인 초기 출력이 픽스처 화면을 덮지 않게 안정화한 에이전트 좌석(governance `probe_seat` 와 같은 규율).
fn agent_pane_settled(fx: &Fx, role: &str, pid: u32) -> Arc<Surface> {
    let s = agent_pane(fx, role, pid);
    std::thread::sleep(Duration::from_millis(600));
    s
}

/// 적색→녹색: X 의 본문이 쓰인 뒤·짝 Return 앞에 권한 창이 떴다(렌더 지연 창) — X 의 CR 은 쓰이지 않는다.
/// 종전: writer 가 간격을 잔 뒤 화면을 보지 않고 CR 을 써 '1. Yes' 를 눌렀다(오승인).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn f1_submit_cr_withheld_when_dialog_rose_after_own_body() {
    let fx = fx("f1-withhold");
    let t = agent_pane_settled(&fx, "worker-1", P + 110);
    let _x = pane(&fx, "worker-2", P + 111);
    paint_at_submit(&t, &DIALOG, 1, 8); // C5b: the screen after the body, at its Return
    assert_eq!(direct(&fx, Some(P + 111), &t, "M|x|AAA")["ok"], json!(true));
    let xr = pair_return(&fx, Some(P + 111), &t);
    assert_eq!(xr["result"]["sent"], json!(true), "Return 요청 응답은 종전 그대로(쓰기 결정은 writer 의 몫): {xr}");
    let o = wait_submit_consumed(&t);
    assert!(!o.inflight, "writer 가 CR 요청을 소비했다: {o:?}");
    assert_eq!(o.since_written_ms, None, "창이 뜬 좌석에 제출 CR 을 썼다 — '1. Yes' 오승인: {o:?}");
    let ev = withheld(&fx);
    assert_eq!(ev.len(), 1, "보류 사실 1건: {ev:?}");
    assert_eq!(ev[0]["payload"]["surface_ref"], json!(cys::surface_ref(t.id)), "{ev:?}");
    assert_eq!(ev[0]["payload"]["armed_by"], json!("machine_body"), "{ev:?}");
}

/// 적색→녹색(재개 · S94 실측): 좌석 캐시(watchdog 5초 틱)가 에이전트가 앉기 **전** 틱의 `Empty` 로 낡은 좌석 —
/// 에이전트 미확인(set_meta 가 내린 `agent_seen=false`). 종전에는 탐침을 걸지 않아(생존 술어 거짓) 같은 창 경합에서
/// CR 이 '1. Yes' 를 눌렀다(S94 좌석 empty 시행만 오승인). 커서가 선택지 행이면 쓰지 않는다.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn f1_submit_cr_withheld_on_stale_empty_seat_before_first_agent_sighting() {
    let fx = fx("f1-stale");
    let t = agent_pane_settled(&fx, "worker-1", P + 115);
    t.seat_cache.store(crate::governance::SeatState::Empty.as_u8(), Ordering::Relaxed);
    t.agent_seen.store(false, Ordering::Relaxed);
    let _x = pane(&fx, "worker-2", P + 116);
    paint_at_submit(&t, &DIALOG, 1, 8); // C5b: the screen after the body, at its Return
    assert_eq!(direct(&fx, Some(P + 116), &t, "M|x|AAA")["ok"], json!(true));
    assert_eq!(pair_return(&fx, Some(P + 116), &t)["result"]["sent"], json!(true));
    let o = wait_submit_consumed(&t);
    assert!(!o.inflight, "writer 가 CR 요청을 소비했다: {o:?}");
    assert_eq!(o.since_written_ms, None, "낡은 Empty 좌석에서 창 위 제출 CR 을 썼다 — '1. Yes' 오승인: {o:?}");
    let ev = withheld(&fx);
    assert_eq!(ev.len(), 1, "보류 사실 1건: {ev:?}");
}

fn named(fx: &Fx, name: &str) -> Vec<Value> {
    fx.daemon.bus.tail(400).into_iter().filter(|e| e["name"] == name).collect()
}

/// X 의 본문 → 권한 창 → X 의 짝 Return(보류)까지 만든 좌석. 반환 = 보류 뒤 관측(쓴 시각 없음 확인 끝).
fn withheld_seat(fx: &Fx, pid: u32) -> Arc<Surface> {
    let t = agent_pane_settled(fx, "worker-1", pid);
    let _x = pane(fx, "worker-2", pid + 1);
    paint_at_submit(&t, &DIALOG, 1, 8); // C5b: the dialog rises after the body, before its Return
    assert_eq!(direct(fx, Some(pid + 1), &t, "M|x|AAA")["ok"], json!(true));
    assert_eq!(pair_return(fx, Some(pid + 1), &t)["result"]["sent"], json!(true));
    let o = wait_submit_consumed(&t);
    assert_eq!(o.since_written_ms, None, "전제: 창 위 제출 CR 은 보류된다: {o:?}");
    assert_eq!(withheld(fx).len(), 1, "전제: 보류 1건");
    t
}

/// 입력줄이 우리 본문 그대로인 유휴 composer(창이 닫힌 뒤의 화면).
fn paint_own_composer(t: &Arc<Surface>) {
    paint(t, &["────────", "❯ M|x|AAA", "────────"], 1, 11);
}

/// 적색→녹색(재개 · S91 dialog 실측): 보류한 제출 CR 은 **버림이 아니라 미룸**이다. 창이 닫히고 입력줄이 그 기계 본문
/// 그대로면 watchdog 틱이 그 CR 을 **한 번** 다시 쓴다. 종전(88a63e22)에는 본문이 입력줄에 남아 큐 틱이 입력줄 점유로
/// 그 좌석을 통째로 세웠다(S91 dialog 폭풍: 150초 동안 큐 배달 0 · 수정 전 판 10건).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn f1_withheld_submit_is_resubmitted_once_after_dialog_closes() {
    let fx = fx("f1-resubmit");
    let t = withheld_seat(&fx, P + 180);
    // 창이 아직 떠 있으면 다시 쓰지 않는다(기록은 남긴다).
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(settle_obs(&t).since_written_ms, None, "창이 떠 있는데 보류 CR 을 다시 썼다 — 오승인");
    assert!(named(&fx, "queue.submit_resubmitted").is_empty());
    // 창이 닫히고 입력줄이 우리 본문 그대로 — 한 번 다시 쓴다.
    paint_own_composer(&t);
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "창이 닫힌 뒤에도 보류 CR 을 다시 쓰지 않았다 — 입력줄 잔여로 큐가 선다: {o:?}");
    let ev = named(&fx, "queue.submit_resubmitted");
    assert_eq!(ev.len(), 1, "재제출 1건: {ev:?}");
    assert_eq!(ev[0]["payload"]["surface_ref"], json!(cys::surface_ref(t.id)), "{ev:?}");
    // 한 번뿐이다(기록 소비) — TUI 가 그 CR 을 삼켜 입력줄이 그대로여도 다시 쓰지 않는다(5초 틱마다 CR 을 되풀이하는 폭주 0).
    std::thread::sleep(Duration::from_millis(200));
    paint_own_composer(&t);
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1, "보류 CR 을 두 번 썼다");
}

/// 음성 대조: kill-switch pause 중에는 다시 쓰지 않고(기록 유지 — resume 뒤 재개), 사람 손이 닿은 줄은 버린다(사람 몫).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn f1_withheld_submit_waits_for_resume_and_yields_to_human() {
    let fx = fx("f1-resubmit-guard");
    let t = withheld_seat(&fx, P + 190);
    paint_own_composer(&t);
    fx.daemon.paused.store(true, Ordering::SeqCst);
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(settle_obs(&t).since_written_ms, None, "pause 중에 보류 CR 을 썼다 — kill-switch 약화");
    fx.daemon.paused.store(false, Ordering::SeqCst);
    // 사람이 본문 뒤에 손을 댔다 — 그 줄은 이제 사람 몫이다(쓰지 않고 기록을 버린다).
    *t.last_human_input.lock().unwrap() = Some(Instant::now());
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(settle_obs(&t).since_written_ms, None, "사람 손이 닿은 줄에 보류 CR 을 썼다");
    let d = named(&fx, "queue.submit_withheld_dropped");
    assert_eq!(d.len(), 1, "버린 사실 1건: {d:?}");
    assert_eq!(d[0]["payload"]["reason"], json!("human"), "{d:?}");
    *t.last_human_input.lock().unwrap() = None;
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    std::thread::sleep(Duration::from_millis(300));
    assert!(named(&fx, "queue.submit_resubmitted").is_empty(), "버린 기록이 되살아났다");
}

/// 음성 대조: 보류 뒤 새 기계 본문이 들어왔으면(데몬 주입의 병합 제출 · 다른 send) 그 기록은 낡았다 — 버린다.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn f1_withheld_submit_dropped_after_newer_machine_body() {
    let fx = fx("f1-resubmit-newer");
    let t = withheld_seat(&fx, P + 200);
    t.inject_track.note_body("M|y|BBB", None);
    paint(&t, &["────────", "❯ M|x|AAA", "────────"], 1, 11);
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(settle_obs(&t).since_written_ms, None, "낡은 보류 기록으로 CR 을 썼다");
    let d = named(&fx, "queue.submit_withheld_dropped");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0]["payload"]["reason"], json!("newer_body"), "{d:?}");
}

/// 음성 대조(③ 방향): 에이전트를 **본 뒤**의 `Empty`(사망 · 종료 통지 전) 좌석은 종전 — 창 잔상이 있어도 쓴다.
#[test]
fn f1_seat_empty_after_agent_was_seen_is_unchanged() {
    let fx = fx("f1-deadseat");
    let t = agent_pane_settled(&fx, "worker-1", P + 117);
    t.seat_cache.store(crate::governance::SeatState::Empty.as_u8(), Ordering::Relaxed);
    t.agent_seen.store(true, Ordering::Relaxed);
    let _x = pane(&fx, "worker-2", P + 118);
    paint_at_submit(&t, &DIALOG, 1, 8); // C5b: the screen after the body, at its Return
    assert_eq!(direct(&fx, Some(P + 118), &t, "M|x|AAA")["ok"], json!(true));
    assert_eq!(pair_return(&fx, Some(P + 118), &t)["result"]["sent"], json!(true));
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "사망 좌석(에이전트를 본 뒤 Empty)은 종전처럼 쓴다: {o:?}");
    assert!(withheld(&fx).is_empty(), "{:?}", withheld(&fx));
}

/// 음성 대조(치명 방향 — 워커 hang): 이미 보이는 창에 대한 Return(master 의 승인 조작)은 쓴다.
#[test]
fn f1_approval_return_on_visible_dialog_is_written() {
    let fx = fx("f1-approve");
    let t = agent_pane_settled(&fx, "worker-1", P + 120);
    let _m = pane(&fx, "master", P + 121);
    paint(&t, &DIALOG, 1, 8);
    let r = pair_return(&fx, Some(P + 121), &t);
    assert_eq!(r["result"]["sent"], json!(true), "{r}");
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "보이는 창에 대한 Return 을 막았다 — 승인 수단 소실(워커 hang): {o:?}");
    assert!(withheld(&fx).is_empty(), "승인 조작에 보류 이벤트: {:?}", withheld(&fx));
}

/// 음성 대조: 선택지 조작(`Down`) 뒤 Return 도 승인 조작이다 — 쓴다(키가 입력 세대를 올려 본문 소유가 끊긴다).
#[test]
fn f1_selector_navigation_then_return_is_written() {
    let fx = fx("f1-nav");
    let t = agent_pane_settled(&fx, "worker-1", P + 130);
    let _m = pane(&fx, "master", P + 131);
    paint(&t, &DIALOG, 1, 8);
    assert_eq!(rpc(&fx, Some(P + 131), "surface.send_key", json!({"surface_id": t.id, "key": "Down"}))["ok"], json!(true));
    paint(&t, &["Do you want to proceed?", "  1. Yes", "❯ 2. No", "  Esc to cancel"], 2, 7);
    let r = pair_return(&fx, Some(P + 131), &t);
    assert_eq!(r["result"]["sent"], json!(true), "{r}");
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "선택지 조작 뒤 Return 을 막았다: {o:?}");
    assert!(withheld(&fx).is_empty(), "{:?}", withheld(&fx));
}

/// 음성 대조(조용한 유실 방향): 본문이 선택지 어휘(`1. Yes …`)로 시작해도 커서행이 **우리 본문**이면 composer 다 — 쓴다.
#[test]
fn f1_composer_body_that_looks_like_a_choice_is_submitted() {
    let fx = fx("f1-quote");
    let t = agent_pane_settled(&fx, "worker-1", P + 140);
    let _x = pane(&fx, "worker-2", P + 141);
    paint_at_submit(&t, &["────────", "❯ 1. Yes please", "────────"], 1, 15); // C5b: the screen after the body, at its Return
    assert_eq!(direct(&fx, Some(P + 141), &t, "1. Yes please")["ok"], json!(true));
    let r = pair_return(&fx, Some(P + 141), &t);
    assert_eq!(r["result"]["sent"], json!(true), "{r}");
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "composer 의 우리 본문을 창으로 오인해 CR 을 막았다: {o:?}");
    assert!(withheld(&fx).is_empty(), "{:?}", withheld(&fx));
}

/// 음성 대조: 평범한 유휴 composer(우리 본문) — 종전처럼 쓴다.
#[test]
fn f1_plain_composer_submit_is_written() {
    let fx = fx("f1-plain");
    let t = agent_pane_settled(&fx, "worker-1", P + 150);
    let _x = pane(&fx, "worker-2", P + 151);
    paint_at_submit(&t, &["────────", "❯ M|x|AAA", "────────"], 1, 11); // C5b: the screen after the body, at its Return
    assert_eq!(direct(&fx, Some(P + 151), &t, "M|x|AAA")["ok"], json!(true));
    assert_eq!(pair_return(&fx, Some(P + 151), &t)["result"]["sent"], json!(true));
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "{o:?}");
    assert!(withheld(&fx).is_empty(), "{:?}", withheld(&fx));
}

/// 킬 스위치(`CYS_SEND_SETTLE=0`) — 제출 CR 보류도 끈다(0.14.42 A2 트리 동작 = 한 노브 롤백).
#[test]
fn f1_kill_switch_disables_submit_cr_withhold() {
    let fx = fx("f1-kill");
    std::env::set_var("CYS_SEND_SETTLE", "0");
    let t = agent_pane_settled(&fx, "worker-1", P + 160);
    let _x = pane(&fx, "worker-2", P + 161);
    paint_at_submit(&t, &DIALOG, 1, 8); // C5b: the screen after the body, at its Return
    assert_eq!(direct(&fx, Some(P + 161), &t, "M|x|AAA")["ok"], json!(true));
    assert_eq!(pair_return(&fx, Some(P + 161), &t)["result"]["sent"], json!(true));
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "끔이면 종전처럼 쓴다: {o:?}");
    assert!(withheld(&fx).is_empty());
}

/// 셸 좌석(agent_meta 없음)은 무변경 — 모달 판정 대상이 아니다.
#[test]
fn f1_shell_seat_submit_cr_unchanged() {
    let fx = fx("f1-shell");
    let t = pane(&fx, "worker-1", P + 170);
    let _x = pane(&fx, "worker-2", P + 171);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(direct(&fx, Some(P + 171), &t, "echo a")["ok"], json!(true));
    std::thread::sleep(Duration::from_millis(60));
    paint(&t, &DIALOG, 1, 8);
    assert_eq!(pair_return(&fx, Some(P + 171), &t)["result"]["sent"], json!(true));
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "셸 좌석은 종전처럼 쓴다: {o:?}");
    assert!(withheld(&fx).is_empty());
}

// ═══════════ ★(0.14.42 · 수정 3회차 FV2-1) 접힌 줄·여러 줄 기계 본문의 제출 CR 을 창으로 오인하지 않는다 ═══════════
//
// 【무엇이 틀렸었나 — 적대 검증 2회차 FV2-1 · 실 claude 2.1.282 · Full 등급 좌석 15/15 보류(베이스 0/9)】 보류 탐침의
// '우리 본문이면 창이 아니다' 예외는 **커서행이 선두 마커로 시작할 때만** 성립했다. 실 claude 는 본문이 한 줄에 다 들어가지
// 않으면(긴 줄이 접힘 · 여러 줄) 커서를 마커 없는 **연속행**(2칸 들여쓰기)에 둔다 → 예외 불성립. 그런데 화면의 모달 어휘는
// 본문 첫 줄(`❯ 1. …`)이나 위에 남은 이전 메시지 에코(`❯ 1. …`)에서 나오고, `modal_left_behind` 는 입력줄이 빈 대기
// 프롬프트일 때만 과거 서명을 면제한다 → 창이 없는데 제출 Return 을 보류했다. 재제출도 같은 술어라 `wait_dialog` 에
// 영구히 머물렀고(상한 = 큐 TTL 6h) 그동안 그 좌석의 큐·H0 생산자·후속 직접 send 가 모두 섰다.
// 【규칙】 ① composer 설명은 **입력 블록 전체**(선두 마커 행 ~ 커서 · 연속행 이음 · 공백 무시 · claude 붙여넣기 자리표시
// `[Pasted text #N …]` 인정)로 본다. ② 입력 블록의 주인이 우리 기계 본문이면 그 블록 **위**의 서명은 전경이 아니다 —
// 블록 **아래**에 그려진 창 서명만 창이다. ③ 재제출 대기에 상한(기록 수명)을 둔다(넘으면 사유 이벤트와 함께 기록을 버린다).
// 창을 누르는 보호(본문 뒤·Return 앞에 뜬 창 · 커서가 창 행)는 그대로다(아래 음성 대조).

const RULE78: &str = "──────────────────────────────────────────────────────────────────────────────";

fn wcol(c: char) -> usize {
    if c.is_ascii() {
        1
    } else {
        2
    }
}

/// 한 논리 줄을 표시 폭 `width` 로 접는다 — 단어 경계(공백) 우선, 한 단어가 폭을 넘으면 글자 경계(한글 무공백·긴 토큰).
fn fold(line: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut cw) = (String::new(), 0usize);
    for word in line.split(' ') {
        let ww: usize = word.chars().map(wcol).sum();
        if !cur.is_empty() && cw + 1 + ww <= width {
            cur.push(' ');
            cur.push_str(word);
            cw += 1 + ww;
            continue;
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
            cw = 0;
        }
        for c in word.chars() {
            if cw + wcol(c) > width {
                out.push(std::mem::take(&mut cur));
                cw = 0;
            }
            cur.push(c);
            cw += wcol(c);
        }
    }
    out.push(cur);
    out
}

/// 실 claude 2.1.282 입력 상자 형상(fatal-v2 실측 screen-end) — 이력 행들 · 괘선 · 첫 행 `❯ ` · 접힌/여러 줄 연속행은
/// 2칸 들여쓰기 · 괘선 · 상태줄 · (선택) 입력 상자 아래에 더 그린 행들. 커서는 본문 끝(마지막 composer 행의 글자 뒤).
/// 반환 = (행들, 커서 행, 커서 열).
fn claude_screen(history: &[&str], composer: &str, below_extra: &[&str]) -> (Vec<String>, u16, u16) {
    let mut rows: Vec<String> = history.iter().map(|s| s.to_string()).collect();
    rows.push(RULE78.to_string());
    let mut first = true;
    let (mut crow, mut ccol) = (0usize, 0usize);
    for logical in composer.split('\n') {
        for seg in fold(logical, 74) {
            let prefix = if first { "❯ " } else { "  " };
            first = false;
            ccol = 2 + seg.chars().map(wcol).sum::<usize>();
            rows.push(format!("{prefix}{seg}"));
            crow = rows.len() - 1;
        }
    }
    rows.push(RULE78.to_string());
    rows.push("  ⏸ manual mode on".to_string());
    rows.extend(below_extra.iter().map(|s| s.to_string()));
    assert!(rows.len() <= 24, "픽스처가 24행 좌석을 넘는다: {}", rows.len());
    (rows, crow as u16, ccol as u16)
}

fn paint_rows(t: &Arc<Surface>, sc: &(Vec<String>, u16, u16)) {
    let lines: Vec<&str> = sc.0.iter().map(|s| s.as_str()).collect();
    paint(t, &lines, sc.1, sc.2);
}

const W1: &str = "1. W1BODY please review the following status report carefully and reply with a short \
                  acknowledgement when done please review the following status report carefully and reply \
                  with a short acknowledgement when done";

/// 발신 좌석의 본문 → (에코가 파서에 닿은 뒤) 화면 `sc` → 짝 Return. 반환 = CR 소비 뒤 관측.
fn body_then_return(fx: &Fx, t: &Arc<Surface>, from: u32, body: &str, sc: &(Vec<String>, u16, u16)) -> crate::state::SubmitSettleObs {
    let lines: Vec<&str> = sc.0.iter().map(|s| s.as_str()).collect();
    paint_at_submit(t, &lines, sc.1, sc.2); // C5b: the screen after the body, at its Return
    let r = direct(fx, Some(from), t, body);
    assert_eq!(r["ok"], json!(true), "전제: 본문 직접 send 통과: {r}");
    assert_eq!(pair_return(fx, Some(from), t)["result"]["sent"], json!(true));
    let o = wait_submit_consumed(t);
    assert!(!o.inflight, "writer 가 CR 요청을 소비했다: {o:?}");
    o
}

/// 적색→녹색(FV2-1 W1·W1d·W1dL·W1dC·W1dS*): 번호로 시작하는 긴 본문이 접혀 커서가 연속행 — 창 없음. 종전: 보류(15/15).
#[test]
fn fv2_wrapped_numbered_body_on_full_seat_is_submitted() {
    let fx = fx("fv2-w1");
    let t = agent_pane_settled(&fx, "worker-1", P + 300);
    let _x = pane(&fx, "worker-2", P + 301);
    let sc = claude_screen(&[], W1, &[]);
    assert!(sc.0.len() >= 5, "전제: 본문이 접혔다(연속행 ≥2): {:?}", sc.0);
    let o = body_then_return(&fx, &t, P + 301, W1, &sc);
    assert!(o.since_written_ms.is_some(), "창이 없는데 접힌 우리 본문의 제출 CR 을 보류했다(FV2-1): {o:?}");
    assert!(withheld(&fx).is_empty(), "{:?}", withheld(&fx));
}

/// 적색→녹색(FV2-1 W2d): 위에 이전 메시지 에코 `❯ 1. …` 가 남은 화면 + 번호 없는 긴 본문(접힘). 종전: 보류.
#[test]
fn fv2_wrapped_body_under_numbered_echo_is_submitted() {
    let fx = fx("fv2-w2");
    let t = agent_pane_settled(&fx, "worker-1", P + 302);
    let _x = pane(&fx, "worker-2", P + 303);
    let body = "W2LONG please review the following status report carefully and reply with a short \
                acknowledgement when done please review the following status report carefully";
    let sc = claude_screen(&["❯ 1. W2SHORT item", "", "⏺ ok", "", "✻ Cooked for 0s · done 7:23 PM"], body, &[]);
    let o = body_then_return(&fx, &t, P + 303, body, &sc);
    assert!(o.since_written_ms.is_some(), "이력 에코 서명으로 접힌 우리 본문의 제출 CR 을 보류했다(FV2-1 W2d): {o:?}");
    assert!(withheld(&fx).is_empty(), "{:?}", withheld(&fx));
}

/// 적색→녹색(FV2-1 M1·M1d): 3줄 번호 목록 — 줄마다 연속행 · 커서는 마지막 줄 끝. 종전: 보류.
#[test]
fn fv2_multiline_numbered_body_is_submitted() {
    let fx = fx("fv2-m1");
    let t = agent_pane_settled(&fx, "worker-1", P + 304);
    let _x = pane(&fx, "worker-2", P + 305);
    let body = "1. MLBODY first item of the report\n2. second item of the report\n3. third item of the report";
    let sc = claude_screen(&[], body, &[]);
    let o = body_then_return(&fx, &t, P + 305, body, &sc);
    assert!(o.since_written_ms.is_some(), "여러 줄 번호 목록 본문의 제출 CR 을 보류했다(FV2-1 M1): {o:?}");
    assert!(withheld(&fx).is_empty(), "{:?}", withheld(&fx));
}

/// 적색→녹색: 800자 초과 또는 줄바꿈 2개 초과 붙여넣기는 실 claude 가 `[Pasted text #N +M lines]` 로 접어 그린다(2.1.282
/// 바이너리 실측 문자열 · 임계 O5=800자 · 줄바꿈 2). 이력에 번호 에코가 있으면 종전은 보류했다.
/// (검체 좌석은 입력을 읽지 않는 `sleep` 이라 tty 입력 버퍼(≈1KiB)를 넘는 본문은 writer 를 막는다 — 줄 수 축으로 만든다.)
#[test]
fn fv2_pasted_text_placeholder_under_numbered_echo_is_submitted() {
    let fx = fx("fv2-paste");
    let t = agent_pane_settled(&fx, "worker-1", P + 306);
    let _x = pane(&fx, "worker-2", P + 307);
    let line = "PASTEBODY status line";
    let body = format!("{line} a\n{line} b\n{line} c\n{line} d");
    assert_eq!(body.matches('\n').count(), 3, "전제: 줄바꿈 3 > 2 → 자리표시");
    let sc = claude_screen(&["❯ 1. earlier numbered request", "", "⏺ ok"], "[Pasted text #1 +3 lines] ", &[]);
    let o = body_then_return(&fx, &t, P + 307, &body, &sc);
    assert!(o.since_written_ms.is_some(), "붙여넣기 자리표시 composer 의 제출 CR 을 보류했다: {o:?}");
    assert!(withheld(&fx).is_empty(), "{:?}", withheld(&fx));
}

/// 적색→녹색: 공백 없는 한글 본문은 글자 경계에서 접힌다(단어 안 줄바꿈) — 이음은 공백 무시로 대조한다.
#[test]
fn fv2_wrapped_korean_body_split_midword_is_submitted() {
    let fx = fx("fv2-ko");
    let t = agent_pane_settled(&fx, "worker-1", P + 308);
    let _x = pane(&fx, "worker-2", P + 309);
    let body = "1. 다음상태보고서를주의깊게검토하고끝나면짧은확인응답을보내주세요".repeat(3);
    let sc = claude_screen(&["❯ 1. 앞선 번호 메시지"], &body, &[]);
    assert!(sc.0.len() >= 6, "전제: 한글 본문이 단어 안에서 접혔다: {:?}", sc.0);
    let o = body_then_return(&fx, &t, P + 309, &body, &sc);
    assert!(o.since_written_ms.is_some(), "단어 안에서 접힌 한글 본문의 제출 CR 을 보류했다: {o:?}");
    assert!(withheld(&fx).is_empty(), "{:?}", withheld(&fx));
}

/// 실 claude 권한 창(입력 상자를 대체) — 커서 행 선택 가능.
fn claude_dialog(cursor_on_last_option: bool) -> (Vec<String>, u16, u16) {
    let rows: Vec<String> = [
        "⏺ Bash(rm -rf build)",
        RULE78,
        " Bash command",
        "",
        "   rm -rf build",
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. Yes, and don't ask again for rm commands in this project",
        "   3. No, and tell Claude what to do differently (esc)",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if cursor_on_last_option {
        (rows, 9, 55)
    } else {
        (rows, 7, 9)
    }
}

/// 음성 대조(치명 방향 — 오승인): 접힌 우리 본문 뒤·Return 앞에 권한 창이 입력 상자를 대체했다 — 커서가 선택지 행이든
/// 그 아래 선택지(들여쓴 연속행 모양)든 보류한다(블록 이음이 창 행을 우리 본문으로 설명하지 않는다).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn fv2_dialog_replacing_wrapped_body_is_still_withheld() {
    for (i, last) in [false, true].into_iter().enumerate() {
        let fx = fx("fv2-dlg");
        let t = agent_pane_settled(&fx, "worker-1", P + 310 + 2 * i as u32);
        let _x = pane(&fx, "worker-2", P + 311 + 2 * i as u32);
        let o = body_then_return(&fx, &t, P + 311 + 2 * i as u32, W1, &claude_dialog(last));
        assert_eq!(o.since_written_ms, None, "창 위 제출 CR 을 썼다 — 오승인(커서 마지막 선택지={last}): {o:?}");
        assert_eq!(withheld(&fx).len(), 1, "보류 1건(커서 마지막 선택지={last})");
    }
}

/// 음성 대조(② 의 경계): 입력 블록의 주인이 우리 본문이어도 블록 **아래**에 창 서명이 그려져 있으면 창이다(보류).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn fv2_dialog_drawn_below_own_composer_is_still_withheld() {
    let fx = fx("fv2-below");
    let t = agent_pane_settled(&fx, "worker-1", P + 320);
    let _x = pane(&fx, "worker-2", P + 321);
    let sc = claude_screen(&[], W1, &[" Do you want to proceed?", " ❯ 1. Yes", "   2. No"]);
    let o = body_then_return(&fx, &t, P + 321, W1, &sc);
    assert_eq!(o.since_written_ms, None, "우리 composer 아래 그려진 창 위에 제출 CR 을 썼다: {o:?}");
    assert_eq!(withheld(&fx).len(), 1);
}

/// 권한 창으로 보류된 접힌 번호 본문 좌석(재제출 검체 전제).
fn withheld_wrapped_seat(fx: &Fx, pid: u32) -> Arc<Surface> {
    let t = agent_pane_settled(fx, "worker-1", pid);
    let _x = pane(fx, "worker-2", pid + 1);
    let o = body_then_return(fx, &t, pid + 1, W1, &claude_dialog(false));
    assert_eq!(o.since_written_ms, None, "전제: 창 위 제출 CR 은 보류된다: {o:?}");
    assert_eq!(withheld(fx).len(), 1, "전제: 보류 1건");
    t
}

/// 적색→녹색(FV2-1 재제출 wait_dialog 영구): 창이 닫히고 접힌 우리 번호 본문이 입력 상자에 돌아왔다 — 한 번 다시 쓴다.
/// 종전: 본문 첫 줄의 `❯ 1.` 서명을 창으로 보아 `wait_dialog` 에 영구히 머물렀다(상한 = 큐 TTL).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn fv2_withheld_wrapped_body_is_resubmitted_after_dialog_closes() {
    let fx = fx("fv2-resub");
    let t = withheld_wrapped_seat(&fx, P + 330);
    paint_rows(&t, &claude_screen(&["❯ 1. earlier numbered request", "", "⏺ ok"], W1, &[]));
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "창이 닫힌 뒤 접힌 우리 본문의 보류 CR 을 다시 쓰지 않았다(wait_dialog 영구): {o:?}");
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1);
}

/// 적색→녹색: 같은 재제출이 대체화면(실 claude 2.1.282 는 alt-screen 상주 · fatal-v2 surface.list alt_screen=true)에서도
/// 된다 — 레이아웃 양성 증거를 '빈 대기 프롬프트로 본 화면'에서 잰다(접힌 본문 연속행은 입력 상자 아래 꼬리가 아니다).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn fv2_withheld_wrapped_body_is_resubmitted_on_alt_screen() {
    let fx = fx("fv2-resub-alt");
    let t = withheld_wrapped_seat(&fx, P + 340);
    t.parser.lock().unwrap_or_else(|e| e.into_inner()).process(b"\x1b[?1049h");
    t.alt_screen.store(true, Ordering::Relaxed);
    *t.last_output.lock().unwrap() = Instant::now() - Duration::from_secs(30);
    paint_rows(&t, &claude_screen(&[], W1, &[]));
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "대체화면에서 접힌 우리 본문의 보류 CR 을 다시 쓰지 않았다: {o:?}");
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1);
}

/// 적색→녹색(FV2-1 fix ⓒ): 재제출 대기에 상한 — 창(또는 창으로 보이는 화면)이 오래 남으면 기록을 버리고 사유 1건.
/// 종전 상한은 큐 TTL(6h)뿐이었다. 쓰기는 0 이다(상한은 쓰지 않는 방향으로만 끝낸다).
/// (R3C-1: 상한은 창이 연달아 열린 시간만 잰다 — 창이 11분 떠 있는 것을 가상 시계로 모사한다.)
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn fv2_withheld_record_dropped_at_wait_cap() {
    let fx = fx("fv2-cap");
    let t = withheld_wrapped_seat(&fx, P + 350);
    // 창은 그대로 떠 있다 — 상한 전에는 기다린다(기록 유지 · 쓰기 0).
    tick(&fx);
    assert!(t.inject_track.withheld().is_some(), "상한 전인데 기록을 버렸다");
    elapse(&fx, Duration::from_secs(11 * 60)); // 창이 11분 떠 있다(그동안 5초 틱마다 wait_dialog)
    tick(&fx);
    assert!(t.inject_track.withheld().is_none(), "상한(10분)을 넘긴 보류 기록이 남았다 — 큐 TTL 까지 wait_dialog");
    assert_eq!(settle_obs(&t).since_written_ms, None, "상한은 쓰지 않는 방향으로만 끝낸다");
    let d = named(&fx, "queue.submit_withheld_dropped");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0]["payload"]["reason"], json!("wait_cap"), "{d:?}");
    assert!(
        d[0]["payload"]["dialog_open_ms"].as_u64().is_some_and(|ms| ms >= 600_000),
        "버림 이벤트가 창이 열려 있던 시간(≥10분)을 싣지 않았다: {d:?}"
    );
}

/// 적색→녹색(② 재제출 판정 일치): 입력 블록의 주인이 우리 본문이면 블록 **위** 서명은 전경이 아니다 — 입력 상자 아래에
/// 괘선·상태줄 대신 레이아웃 증거가 아닌 안내 행(실 claude 2.1.282 실측 `paste again to expand`)만 보이는 프레임에서도
/// 재제출은 보류 탐침과 같은 판정을 쓴다(공유 전경 술어로 재면 이력 에코 `❯ 1. …` 가 '과거'로 면제되지 않아 wait_prompt).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn fv2_resubmit_ignores_signatures_above_own_composer_without_trailer() {
    let fx = fx("fv2-resub-notrail");
    let t = withheld_wrapped_seat(&fx, P + 360);
    let (mut rows, cr, cc) = claude_screen(&["❯ 1. earlier numbered request", "", "⏺ ok"], W1, &[]);
    rows.truncate(cr as usize + 1); // 입력 상자 아래 괘선·상태줄 없음
    rows.push("  paste again to expand".to_string());
    assert!(
        cys::readiness::modal_foreground(&rows.join("\n"), Some("❯")).is_some(),
        "형상 대조 실패: 이 화면은 공유 전경 술어에서 양성이어야 한다(아래 판정이 무의미해진다)"
    );
    paint_rows(&t, &(rows, cr, cc));
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "블록 위 이력 서명 때문에 재제출이 멈췄다(탐침과 판정 불일치): {o:?}");
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1);
}

// ═══════════ ★(0.14.42 · 수정 4회차 R3C-1) 보류 기록의 창 대기 상한은 '창이 열려 있는 시간'만 잰다 ═══════════
//
// 【무엇이 틀렸었나】 수정 3회차(d59a1f5e)의 수명 상한 10분이 문서('창이 10분 안에 닫히지 않으면')와 달리 보류 시각부터
// **모든** 대기에 걸렸다 — 창이 몇 초 만에 승인돼 닫혀도 에이전트가 그 작업을 10분 넘게 이어 가면(`wait_prompt`) 기록을
// `wait_cap` 으로 버렸고, kill-switch pause 동안(틱이 곧바로 반환해 경과만 쌓임)에도 같았다. 상한 검사가 상태 검사보다
// 앞이었다. 결과: 작업이 끝난 뒤 본문이 입력 상자에 미제출로 남고(CLI 는 이미 OK) 그 좌석 큐가 입력줄 점유로 섰다
// (실 claude LT2 2/2 · 상한만 끈 진단판은 재제출·도달).
// 【규칙】 상한은 재제출 틱이 창(질문·선택 창 ∨ 승인 대기)을 **연달아 열린 것으로 본** 시간에만 걸린다. 창이 닫힌 것을 본
// 틱에서 그 시계는 0 으로 돌아가고(다음 창은 새 창), pause 동안은 멈춘다. 창이 닫힌 뒤 프롬프트 경계 복귀를 기다리는
// 동안의 외곽 상한은 큐 TTL(큐 항목과 같은 pause 크레딧)이다. 그 긴 대기 중에도 사람 손·새 기계 본문·빈 줄이면 종전대로
// 버리고, 재제출은 기록 1건당 한 번이다.

/// 시간 경과 모사 — 재제출 틱의 가상 시계를 `d` 만큼 앞으로 민다(= 직전 틱 뒤로 `d` 가 흘렀다).
fn elapse(fx: &Fx, d: Duration) {
    fx.vclock.set(fx.vclock.get() + d);
}

/// 가상 시계의 재제출 틱 1회(watchdog 이 부르는 것과 같은 본체).
fn tick_now(fx: &Fx) {
    crate::governance::resubmit_withheld_submits_at(&fx.daemon, Instant::now() + fx.vclock.get());
}

/// 창이 닫혔고 에이전트가 그 작업을 하는 중(스피너) — 입력 상자에는 우리 본문이 그대로 있다.
fn paint_working_own_composer(t: &Arc<Surface>) {
    paint(t, &["✻ Cogitating… (esc to interrupt)", "────────", "❯ M|x|AAA", "────────"], 2, 11);
}

fn tick(fx: &Fx) {
    tick_now(fx);
    std::thread::sleep(Duration::from_millis(150));
}

fn dropped(fx: &Fx) -> Vec<Value> {
    named(fx, "queue.submit_withheld_dropped")
}

/// 창이 2초 만에 승인돼 닫히고, 에이전트가 그 작업을 11분 한 뒤 유휴 — 기록은 남아 있다가 한 번 재제출된다.
fn long_turn_after_quick_approval(fx: &Fx, pid: u32) -> Arc<Surface> {
    let t = withheld_seat(fx, pid);
    tick(fx); // 창이 떠 있다 — 기다린다
    elapse(fx, Duration::from_secs(2));
    paint_working_own_composer(&t); // 2초 뒤 승인 — 창이 닫히고 작업 시작
    tick(fx);
    assert!(named(fx, "queue.submit_resubmitted").is_empty(), "전제: 작업 중에는 다시 쓰지 않는다");
    assert!(t.inject_track.withheld().is_some(), "전제: 작업 중 기록 유지");
    elapse(fx, Duration::from_secs(11 * 60)); // 작업 11분(그동안 5초 틱마다 wait_prompt)
    tick(fx);
    assert!(
        t.inject_track.withheld().is_some(),
        "창은 2초 만에 닫혔는데 작업 대기 11분에 기록을 버렸다(창 대기 상한이 작업 대기에 산입): {:?}",
        dropped(fx)
    );
    assert!(dropped(fx).is_empty(), "{:?}", dropped(fx));
    assert_eq!(settle_obs(&t).since_written_ms, None, "작업 중에 보류 CR 을 썼다");
    t
}

/// 적색→녹색(R3C-1 결과 1): 창 2초 승인 뒤 에이전트 11분 작업 → 유휴가 되면 한 번 재제출(두 번째는 없다).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn r3c_long_agent_turn_after_quick_approval_resubmits_once() {
    let fx = fx("r3c-longturn");
    let t = long_turn_after_quick_approval(&fx, P + 400);
    paint_own_composer(&t); // 작업이 끝나 유휴 — 입력 상자는 우리 본문 그대로
    tick_now(&fx);
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "장기 작업 뒤 유휴인데 보류 CR 을 다시 쓰지 않았다(조용한 미도달): {o:?}");
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1);
    // 1회성 — 그 CR 을 TUI 가 삼켜 입력줄이 그대로여도 다시 쓰지 않는다.
    paint_own_composer(&t);
    tick(&fx);
    elapse(&fx, Duration::from_secs(60));
    tick(&fx);
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1, "보류 CR 을 두 번 썼다(폭주)");
    assert!(dropped(&fx).is_empty(), "{:?}", dropped(&fx));
}

/// 적색→녹색(R3C-1 결과 3 · FV1-1 'pause 동안 동결 · resume 뒤 재개'): pause 11분 동안 창이 닫혔고 입력줄은 우리 본문
/// 그대로 — pause 중에는 쓰지 않고, resume 뒤 한 번 재제출한다(pause 시간은 창 대기 상한에 들지 않는다).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn r3c_long_pause_then_resume_resubmits_once() {
    let fx = fx("r3c-longpause");
    let t = withheld_seat(&fx, P + 410);
    tick(&fx); // 창이 떠 있다
    fx.daemon.paused.store(true, Ordering::SeqCst);
    elapse(&fx, Duration::from_secs(11 * 60));
    paint_own_composer(&t); // pause 중에 창이 닫혔다
    tick(&fx); // pause 중 틱(5초마다) — 아무것도 쓰지 않는다
    assert_eq!(settle_obs(&t).since_written_ms, None, "pause 중에 보류 CR 을 썼다 — kill-switch 약화");
    assert!(named(&fx, "queue.submit_resubmitted").is_empty());
    assert!(t.inject_track.withheld().is_some(), "pause 중 기록 유지");
    fx.daemon.paused.store(false, Ordering::SeqCst);
    tick_now(&fx);
    let o = wait_submit_consumed(&t);
    assert!(
        o.since_written_ms.is_some(),
        "resume 뒤 유휴 입력줄(우리 본문)인데 재제출하지 않았다 — pause 시간이 상한에 산입: {:?}",
        dropped(&fx)
    );
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1);
    assert!(dropped(&fx).is_empty(), "{:?}", dropped(&fx));
}

/// 적색→녹색 + 상한 보존: 창이 6분 열린 채 pause 30분(창 그대로) → resume 뒤에도 기록 유지(pause 는 창 시계를 멈춘다) →
/// 창이 5분 더 열려 누적 11분이면 `wait_cap` 으로 버린다(쓰기 0). 상한 자체(창이 10분 안에 닫히지 않으면)는 그대로다.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn r3c_pause_freezes_dialog_clock_and_cap_still_fires_on_open_window() {
    let fx = fx("r3c-freeze");
    let t = withheld_seat(&fx, P + 420);
    tick(&fx);
    elapse(&fx, Duration::from_secs(6 * 60));
    tick(&fx); // 창이 6분째 열려 있다
    assert!(t.inject_track.withheld().is_some(), "6분 — 상한 전");
    fx.daemon.paused.store(true, Ordering::SeqCst);
    elapse(&fx, Duration::from_secs(30 * 60));
    tick(&fx); // pause 중 틱
    fx.daemon.paused.store(false, Ordering::SeqCst);
    tick(&fx); // resume — 창은 여전히 열려 있다(창 시계 약 6분)
    assert!(
        t.inject_track.withheld().is_some(),
        "창이 열린 시간은 약 6분인데 pause 30분을 더해 기록을 버렸다: {:?}",
        dropped(&fx)
    );
    assert!(dropped(&fx).is_empty(), "{:?}", dropped(&fx));
    elapse(&fx, Duration::from_secs(5 * 60));
    tick(&fx); // 창 누적 약 11분
    assert!(t.inject_track.withheld().is_none(), "창이 11분 열려 있었는데 기록이 남았다(상한 소실)");
    let d = dropped(&fx);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0]["payload"]["reason"], json!("wait_cap"), "{d:?}");
    assert_eq!(settle_obs(&t).since_written_ms, None, "상한은 쓰지 않는 방향으로만 끝낸다");
    assert!(named(&fx, "queue.submit_resubmitted").is_empty());
}

/// 적색→녹색: 상한은 **한 창**이 10분 안에 닫히지 않을 때다 — 8분 창이 닫히고(작업) 다음 창이 8분 열려 있어도 버리지
/// 않는다. 두 번째 창이 닫히고 유휴가 되면 한 번 재제출한다.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn r3c_dialog_clock_restarts_when_window_closes() {
    let fx = fx("r3c-rewin");
    let t = withheld_seat(&fx, P + 430);
    tick(&fx);
    elapse(&fx, Duration::from_secs(8 * 60));
    tick(&fx); // 첫 창 8분
    paint_working_own_composer(&t); // 첫 창이 닫혔다
    tick(&fx);
    paint(&t, &DIALOG, 1, 8); // 두 번째 창
    tick(&fx);
    elapse(&fx, Duration::from_secs(8 * 60));
    tick(&fx); // 두 번째 창 8분(보류 뒤 16분)
    assert!(
        t.inject_track.withheld().is_some(),
        "어느 창도 10분을 넘지 않았는데 기록을 버렸다: {:?}",
        dropped(&fx)
    );
    paint_own_composer(&t);
    tick_now(&fx);
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "창이 닫히고 유휴인데 재제출하지 않았다: {o:?} {:?}", dropped(&fx));
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1);
}

/// 음성 대조(종전대로 버림): 긴 작업 대기 중에도 사람 손 · 새 기계 본문 · 빈 줄이면 쓰지 않고 그 사유로 버린다.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn r3c_long_wait_still_yields_to_human_newer_body_and_empty_line() {
    for (i, case) in ["human", "newer_body", "line_empty"].into_iter().enumerate() {
        let fx = fx("r3c-yield");
        let t = long_turn_after_quick_approval(&fx, P + 440 + 2 * i as u32);
        match case {
            "human" => {
                *t.last_human_input.lock().unwrap() = Some(Instant::now());
                paint_own_composer(&t);
            }
            "newer_body" => {
                t.inject_track.note_body("M|y|BBB", None);
                paint_own_composer(&t);
            }
            _ => paint(&t, &["────────", "❯ ", "────────"], 1, 2),
        }
        tick(&fx);
        assert_eq!(settle_obs(&t).since_written_ms, None, "{case}: 보류 CR 을 썼다");
        assert!(named(&fx, "queue.submit_resubmitted").is_empty(), "{case}");
        let d = dropped(&fx);
        assert_eq!(d.len(), 1, "{case}: {d:?}");
        assert_eq!(d[0]["payload"]["reason"], json!(case), "{case}: {d:?}");
        assert!(t.inject_track.withheld().is_none(), "{case}: 기록이 남았다");
    }
}

/// 외곽 상한(큐 TTL)은 창이 닫힌 뒤 대기에도 그대로다 — pause 가 아닌 대기가 TTL 을 넘으면 `expired` 로 버린다(쓰기 0).
/// 큐 항목과 같은 pause 크레딧: 긴 pause(TTL 초과) 뒤 resume 한 유휴 입력줄은 재제출한다.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn r3c_queue_ttl_bounds_post_close_wait_with_pause_credit() {
    let ttl = crate::state::queue_ttl_default_secs();
    assert!(ttl > 0, "전제: 큐 TTL 켜짐");
    // (가) 작업이 TTL 을 넘게 이어졌다 — 버린다.
    let fx1 = fx("r3c-ttl");
    let t = long_turn_after_quick_approval(&fx1, P + 460);
    elapse(&fx1, Duration::from_secs(ttl));
    tick(&fx1);
    let d = dropped(&fx1);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0]["payload"]["reason"], json!("expired"), "{d:?}");
    assert_eq!(settle_obs(&t).since_written_ms, None);
    drop(fx1);
    // (나) TTL 을 넘는 pause — pause 크레딧으로 버리지 않고 resume 뒤 재제출.
    let fx2 = fx("r3c-ttl-pause");
    let t = withheld_seat(&fx2, P + 470);
    paint_own_composer(&t);
    fx2.daemon.paused.store(true, Ordering::SeqCst);
    tick(&fx2);
    elapse(&fx2, Duration::from_secs(ttl + 3600));
    tick(&fx2);
    fx2.daemon.paused.store(false, Ordering::SeqCst);
    tick_now(&fx2);
    let o = wait_submit_consumed(&t);
    assert!(
        o.since_written_ms.is_some(),
        "TTL 을 넘는 pause 뒤 유휴 입력줄에서 재제출하지 않았다(큐 항목은 pause 크레딧으로 산다): {:?}",
        dropped(&fx2)
    );
    assert_eq!(named(&fx2, "queue.submit_resubmitted").len(), 1);
}

/// ★1.1.8 K17·H7(판정 갈림 H7 틈 닫음) — 거부 모드(`refuse_on_approval`)의 Return(순환 `/clear` 의 제출 키)도 S21 인계 표식을
/// 올린다 → 그 CR 직후 다른 발신자의 본문은 분리 보류(`submit_settling`)를 받는다(종전 우리 `SubmitGuarded` 는 표식 밖이라 그 본문이
/// 대기 CR 바로 뒤에 붙을 수 있었다). writer 가 CR 을 쓰면 표식이 내려간다. CR 을 싣지 않는 거부 키(C-u · 간격 없는 `Data` 경로였던 키)는
/// 표식에 손대지 않는다(제출이 아니다).
/// (윈도우 `ignore` 집합 44 핀(`r2f_dm_windows_ignore_attributes_are_exactly_the_decided_set_of_44`)을 늘리지 않도록 속성 대신 분리 보류
/// 단언만 `cfg!(unix)` 로 가른다 — 표식 자체는 OS 공통이다.)
#[test]
fn k17_refuse_mode_return_raises_settle_marker_but_cancel_key_does_not() {
    let fx = fx("k17-refuse");
    let t = agent_pane(&fx, "worker-1", P + 90);
    let _x = pane(&fx, "worker-2", P + 91);
    let _y = pane(&fx, "worker-3", P + 92);
    let obs = |s: &Arc<Surface>| s.inject_track.submit_settle_obs(crate::state::settle_mono_ms(), 2000);
    let cr = CrLatch::on(&t);
    assert_eq!(direct(&fx, Some(P + 91), &t, "M|x|AAA")["ok"], json!(true));
    let r = rpc(&fx, Some(P + 91), "surface.send_key", json!({
        "surface_id": t.id, "key": "Return", "refuse_on_approval": true,
    }));
    assert_eq!(r["result"]["sent"], json!(true), "창 없는 화면의 거부 모드 Return 은 쓴다: {r}");
    restamp_handed(&t);
    let o = obs(&t);
    // ★(TICKET=cysr-flaky-1226) 걸쇠가 CR 을 붙들고 있으므로 「인계됐고 아직 대기 중」 하나만 맞다(종전엔 writer 가 먼저 끝내는 때를 함께 받아 줬다).
    assert!(o.handed_age_ms.is_some() && o.inflight && o.pending == 1, "거부 모드 Return 도 인계 표식(H7): {o:?}");
    if cfg!(unix) {
        let y = direct(&fx, Some(P + 92), &t, "M|y|BBB");
        assert!(msg(&y).contains("[draft_gate:submit_settling]"), "대기 CR 뒤 본문은 분리 보류: {y}");
    }
    cr.release();
    let deadline = Instant::now() + Duration::from_secs(20);
    while obs(&t).inflight && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let o = obs(&t);
    assert!(!o.inflight && o.pending == 0 && o.since_written_ms.is_some(), "writer 가 CR 을 쓰면 표식이 내려간다: {o:?}");

    let k = agent_pane(&fx, "worker-4", P + 93);
    let c = rpc(&fx, Some(P + 91), "surface.send_key", json!({
        "surface_id": k.id, "key": "C-u", "refuse_on_approval": true,
    }));
    assert_eq!(c["result"]["sent"], json!(true), "{c}");
    std::thread::sleep(Duration::from_millis(50));
    let ko = obs(&k);
    assert!(!ko.inflight && ko.pending == 0 && ko.since_written_ms.is_none(), "C-u 는 제출 CR 표식 밖: {ko:?}");
}

/// ★(0.14.52 · S-a C7d · I10) Byte-exact accounting for a withheld Return (design 4.5): while the Return is withheld the
/// input count is the body's bytes (the Return was never written), owned by its sender; the resubmission accepts exactly
/// that count at the same input generation, and its Return brings the count to 0 - once. Before C7d the settlement counted
/// the unwritten Return (count 0) so that the resubmission's "count == 0" rule would hold.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn c7d_withheld_return_counts_the_body_bytes_and_is_resubmitted_once() {
    let fx = fx("c7d-exact");
    let t = withheld_seat(&fx, P + 190);
    let held = t.pending_input_bytes.load(Ordering::Relaxed);
    assert!(held > 0, "a withheld Return was counted as written: the composer holds the body, the count says {held}");
    assert!(t.pending_input_owner().is_some(), "the withheld body is its sender's machine residue (owner stamped)");
    paint_own_composer(&t);
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "the withheld Return was not resubmitted after the dialog closed: {o:?}");
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1);
    assert_eq!(t.pending_input_bytes.load(Ordering::Relaxed), 0, "the resubmitted Return ends the line");
}

/// ★(0.14.52 · S-a C7d · I10) The resubmission's count check is generation-bound: a foreign input-count write after the
/// withheld settlement - even one that leaves the same number - means the composer is no longer known to be exactly that
/// body, so the Return is not resubmitted.
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn c7d_withheld_return_is_not_resubmitted_after_a_foreign_count_write() {
    let fx = fx("c7d-foreign");
    let t = withheld_seat(&fx, P + 192);
    let held = t.pending_input_bytes.load(Ordering::Relaxed);
    t.set_pending_input(held); // same count, new generation
    paint_own_composer(&t);
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(settle_obs(&t).since_written_ms, None, "resubmitted over a foreign count write");
    assert!(named(&fx, "queue.submit_resubmitted").is_empty());
}

// ═══════════ ★(cysr-queued-paste-submit) 큐 배달 Return 이 먹힌 뒤의 제출 확인 · 상한 있는 재시도 ═══════════
//
// 【재현 모형】 큐 인계는 본문 → 400ms → Return 한 번이다. TUI 가 붙여넣기 처리를 늦게 끝내면 Return 이 빈 줄을 누르고 본문은
// `[Pasted text #N +M lines]` 로 입력줄에 미제출로 남는다(윈 dept-1 11-09 · 벤더 #28137). 검체는 그 **뒤의 화면**(입력줄 = 우리
// 본문의 접힘 자리표시)을 직접 그리고, 결판이 세운 기록으로 watchdog 틱 함수를 구동한다. 시계는 `now` 를 앞당겨 싣는다.
// 윈도우에서도 돈다(현장 결함이 윈도우다) — 같은 좌석 픽스처의 f1_plain_composer_submit_is_written 등 20건이 윈도우 CI 에서 도는 것과 같은 조건.

const QPS_BODY: &str = "[QPS] 큐 배달 본문 머리\n01 첫째 줄\n02 둘째 줄\n03 셋째 줄";

/// 입력줄 = 우리 본문의 접힘 자리표시(실 claude 2.1.3xx 가 그리는 꼴).
fn paint_folded_own(t: &Arc<Surface>) {
    paint(t, &["────────", "❯ [Pasted text #9 +3 lines] ", "────────"], 1, 40);
}

fn paint_empty_prompt(t: &Arc<Surface>) {
    paint(t, &["────────", "❯ ", "────────"], 1, 2);
}

/// 큐 결판이 막 Return 을 쓴 좌석 — 마지막 기계 본문 = QPS_BODY · 제출 확인 기록 1건 · 입력줄에 접힘 잔여.
fn swallowed_seat(fx: &Fx, pid: u32) -> Arc<Surface> {
    let t = agent_pane_settled(fx, "worker-1", pid);
    t.inject_track.note_body(QPS_BODY, None);
    crate::governance::arm_queue_submit_check(&t, QPS_BODY, Some(99), "q-test.1", "send", false, None);
    assert!(t.inject_track.submit_check().is_some(), "전제: 기록이 섰다");
    paint_folded_own(&t);
    t
}

fn step_at(fx: &Fx, t: &Arc<Surface>, base: Instant, ms: u64) -> &'static str {
    crate::governance::recheck_queue_submit_one(&fx.daemon, t, base + Duration::from_millis(ms))
}

/// 위가 접힌 입력 상자(실 claude 2.1.358 의 꼴) — 긴 우리 본문의 끝 15줄만 보인다. `above` = 그 위에 보이는 줄들.
fn paint_long_own(t: &Arc<Surface>, above: &[&str], body: &[String]) {
    let fold = format!("─── ↑ {} more {}", body.len() - 15, "─".repeat(50));
    let mut rows: Vec<String> = above.iter().map(|x| x.to_string()).collect();
    rows.push(fold);
    rows.extend(body[body.len() - 15..].iter().map(|l| format!("  {l}")));
    let (row, col) = (rows.len() as u16 - 1, 2 + body.last().unwrap().chars().count() as u16);
    rows.push("─".repeat(70));
    rows.push("  ⏵⏵ auto mode on".into());
    paint(t, &rows.iter().map(String::as_str).collect::<Vec<_>>(), row, col);
}

/// ★1.1.28(TICKET=cysr-1128-clearfence-1226 ㉱) 적색→녹색: 긴 글이라 위가 접힌 입력칸이면 `❯` 가 화면 밖이다 — 위에 지난 `❯` 가 하나도 안 보여도(답 글만 가득)
/// 먹힌 Return 을 다시 쓴다. 종전: 빈 입력칸으로 바꿔 본 화면에는 `❯` 가 있는데 「마커를 봤는가」 는 원래 화면의 거짓을 물려받아 10분 기다리다 포기했다.
/// 대조: 같은 화면 위에 지난 `❯` 가 있으면 종전에도 됐다 · 다른 사람 글이 섞였으면 어느 쪽도 쓰지 않는다.
#[test]
fn qps_swallowed_return_is_retried_when_the_folded_composer_hides_every_marker() {
    let fx = fx("qps-folded");
    let body: Vec<String> = (0..40).map(|i| format!("line {i:02} of the long order")).collect();
    let joined = body.join("\n");
    for (i, (tag, above)) in [("marker above", ["❯ HELLO", "⏺ ok"]), ("answers only", ["⏺ answer one", "  answer two"])].iter().enumerate() {
        let t = agent_pane_settled(&fx, &format!("worker-{}", i + 1), P + 330 + i as u32);
        t.inject_track.note_body(&joined, None);
        crate::governance::arm_queue_submit_check(&t, &joined, Some(99), "q-fold.1", "send", false, None);
        let base = Instant::now();
        let mut other = body.clone();
        other.last_mut().unwrap().push_str(" typed by a person");
        paint_long_own(&t, above, &other);
        assert_ne!(step_at(&fx, &t, base, 2_100), "resent", "{tag}: 우리 글이 아닌 것이 섞인 줄은 제출하지 않는다");
        paint_long_own(&t, above, &body);
        let w0 = t.inject_track.wrote();
        assert_eq!(step_at(&fx, &t, base, 2_200), "resent", "{tag}");
        let o = wait_submit_consumed(&t);
        assert!(o.since_written_ms.is_some(), "{tag}: 재시도 Return 을 PTY 에 썼다: {o:?}");
        assert_eq!(t.inject_track.wrote() - w0, 1, "{tag}: 한 번만");
    }
}

/// 적색→녹색: Return 이 먹혀 입력줄에 우리 본문이 남으면 Return 을 다시 쓴다 — 간격(2·4·8초)을 지키고 상한 3회,
/// 그래도 남으면 `queue.submit_unconfirmed` **정확히 1건** 뒤 기록을 닫는다(이후 틱은 쓰기 0 = 폭주 0 · 종전 보류로 복귀).
/// 종전: 기록·재시도가 없어 그 좌석 큐 전체가 사람 Enter 를 기다리다 TTL 에 만료됐다.
#[test]
fn qps_swallowed_queue_return_retried_three_times_then_alerts_once() {
    let fx = fx("qps-retry");
    let t = swallowed_seat(&fx, P + 300);
    let base = Instant::now();
    assert_eq!(step_at(&fx, &t, base, 500), "spacing", "첫 간격(2초) 전에는 쓰지 않는다");
    let w0 = t.inject_track.wrote();
    let mut at = 2_100;
    for (i, gap) in [4_100u64, 8_100, 0].iter().enumerate() {
        paint_folded_own(&t);
        assert_eq!(step_at(&fx, &t, base, at), "resent", "{}번째 재시도", i + 1);
        let o = wait_submit_consumed(&t);
        assert!(o.since_written_ms.is_some(), "재시도 Return 을 PTY 에 썼다: {o:?}");
        paint_folded_own(&t);
        if *gap > 0 {
            assert_eq!(step_at(&fx, &t, base, at + 500), "spacing", "간격 안에서는 다시 쓰지 않는다");
        }
        at += gap;
    }
    assert_eq!(t.inject_track.wrote() - w0, 3, "재시도 Return 은 정확히 3번");
    assert_eq!(named(&fx, "queue.submit_retried").len(), 3);
    // 상한 소진 — 마지막 Return 결과 대기(8초) 전에는 경보도 쓰기도 없다.
    assert_eq!(step_at(&fx, &t, base, at + 1_000), "final");
    assert_eq!(step_at(&fx, &t, base, at + 8_100), "unconfirmed");
    let ev = named(&fx, "queue.submit_unconfirmed");
    assert_eq!(ev.len(), 1, "경보 1건: {ev:?}");
    assert_eq!(ev[0]["payload"]["tries"], json!(3), "{ev:?}");
    assert_eq!(ev[0]["payload"]["queue_entry_id"], json!("q-test.1"), "{ev:?}");
    assert!(t.inject_track.submit_check().is_none(), "기록이 닫혔다");
    // 이후 틱 — 쓰기 0 · 경보 0(같은 항목 1회).
    for k in 0..5 {
        assert_eq!(step_at(&fx, &t, base, at + 20_000 + k * 10_000), "none");
    }
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(t.inject_track.wrote() - w0, 3, "상한 뒤 Return 을 더 썼다 — 폭주");
    assert_eq!(named(&fx, "queue.submit_unconfirmed").len(), 1, "경보를 되풀이했다");
}

/// 재시도 뒤 입력줄이 비면(제출됨) 기록을 닫고 `queue.submit_recovered` 1건 — 더 쓰지 않는다.
#[test]
fn qps_retry_recovers_when_line_empties() {
    let fx = fx("qps-recover");
    let t = swallowed_seat(&fx, P + 310);
    let base = Instant::now();
    assert_eq!(step_at(&fx, &t, base, 2_100), "resent");
    wait_submit_consumed(&t);
    paint_empty_prompt(&t);
    assert_eq!(step_at(&fx, &t, base, 7_000), "line_empty");
    let ev = named(&fx, "queue.submit_recovered");
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert_eq!(ev[0]["payload"]["tries"], json!(1), "{ev:?}");
    assert!(t.inject_track.submit_check().is_none());
}

/// 정상 배달(Return 이 먹히지 않음): 입력줄이 비어 있으면 정착 창(6초) 뒤 **조용히** 닫는다 — 이벤트 0 · 쓰기 0.
/// 정착 창 안의 빈 줄로는 닫지 않는다(먹힌 Return 뒤 붙여넣기가 늦게 그려지는 창).
#[test]
fn qps_normal_delivery_closes_silently_after_settle() {
    let fx = fx("qps-normal");
    let t = swallowed_seat(&fx, P + 320);
    paint_empty_prompt(&t);
    let base = Instant::now();
    let w0 = t.inject_track.wrote();
    assert_eq!(step_at(&fx, &t, base, 1_000), "line", "정착 창 안에서는 닫지 않는다");
    assert_eq!(step_at(&fx, &t, base, 6_500), "line_empty");
    assert!(t.inject_track.submit_check().is_none());
    assert_eq!(t.inject_track.wrote(), w0, "쓰기 0");
    for n in ["queue.submit_retried", "queue.submit_recovered", "queue.submit_unconfirmed"] {
        assert!(named(&fx, n).is_empty(), "정상 배달에 {n} 를 냈다");
    }
}

/// 음성 대조(실례 ③ — 오너가 직접 붙인 글): 사람 손이 닿은 줄에는 쓰지 않고 기록을 닫는다.
/// kill-switch pause 중에는 쓰지도 닫지도 않는다(기록 유지).
#[test]
fn qps_yields_to_human_and_pause() {
    let fx = fx("qps-human");
    let t = swallowed_seat(&fx, P + 330);
    let w0 = t.inject_track.wrote();
    fx.daemon.paused.store(true, Ordering::SeqCst);
    crate::governance::recheck_queue_submits(&fx.daemon);
    assert!(t.inject_track.submit_check().is_some(), "pause 중 기록 유지");
    fx.daemon.paused.store(false, Ordering::SeqCst);
    *t.last_human_input.lock().unwrap() = Some(Instant::now());
    assert_eq!(step_at(&fx, &t, Instant::now(), 2_100), "human");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(t.inject_track.wrote(), w0, "사람 손이 닿은 줄에 Return 을 썼다");
    assert!(t.inject_track.submit_check().is_none());
}

/// 세션 기록(user 레코드)이 이미 제출을 말하면 화면이 낡아 우리 본문으로 보여도 쓰지 않는다(판정원 = 기록 · 화면 ≠ 제출).
/// ★(codex 1R QPS-1) 기준점은 **인계 순간** 스냅숏이다 — 레코드가 Return 과 결판(arm) **사이**에 붙어도 증거로 센다.
#[test]
fn qps_transcript_user_record_vetoes_resend() {
    use std::io::Write as _;
    let fx = fx("qps-transcript");
    let t = agent_pane_settled(&fx, "worker-1", P + 340);
    let tr = fx.dir.join("sess.jsonl");
    std::fs::write(&tr, "{\"type\":\"user\",\"message\":{\"content\":\"이전 대화\"}}\n").unwrap();
    *t.registered_transcript.lock().unwrap() = Some(tr.to_string_lossy().into_owned());
    let snap = crate::governance::transcript_snapshot(&t); // 인계 순간
    assert!(snap.is_some(), "전제: 기록 경로·길이를 안다");
    t.inject_track.note_body(QPS_BODY, None);
    // Return 이 처리돼 user 레코드가 결판(arm) **전에** 붙었다.
    let line = json!({"type": "user", "message": {"content": QPS_BODY}}).to_string();
    std::fs::OpenOptions::new().append(true).open(&tr).unwrap().write_all(format!("{line}\n").as_bytes()).unwrap();
    crate::governance::arm_queue_submit_check(&t, QPS_BODY, None, "q-test.2", "send", false, snap);
    paint_folded_own(&t); // 낡은 화면 사본 — 우리 본문으로 보인다
    let w0 = t.inject_track.wrote();
    assert_eq!(step_at(&fx, &t, Instant::now(), 2_100), "confirmed_transcript");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(t.inject_track.wrote(), w0, "제출된 본문에 Return 을 다시 썼다");
}

/// ★(codex 1R QPS-4) 마지막 재전송이 실제로 제출됐으면(기록에 user 레코드) 포기 직전에도 기록을 본다 — unconfirmed 가 아니라 recovered.
#[test]
fn qps_giveup_checks_transcript_first() {
    use std::io::Write as _;
    let fx = fx("qps-giveup-tr");
    let t = agent_pane_settled(&fx, "worker-1", P + 360);
    let tr = fx.dir.join("sess.jsonl");
    std::fs::write(&tr, "").unwrap();
    *t.registered_transcript.lock().unwrap() = Some(tr.to_string_lossy().into_owned());
    let snap = crate::governance::transcript_snapshot(&t);
    t.inject_track.note_body(QPS_BODY, None);
    crate::governance::arm_queue_submit_check(&t, QPS_BODY, None, "q-test.3", "send", false, snap);
    let base = Instant::now();
    let mut at = 2_100;
    for gap in [4_100u64, 8_100, 0] {
        paint_folded_own(&t);
        assert_eq!(step_at(&fx, &t, base, at), "resent");
        wait_submit_consumed(&t);
        at += gap;
    }
    let line = json!({"type": "user", "message": {"content": QPS_BODY}}).to_string();
    std::fs::OpenOptions::new().append(true).open(&tr).unwrap().write_all(format!("{line}\n").as_bytes()).unwrap();
    paint_folded_own(&t); // 화면은 낡아 그대로
    assert_eq!(step_at(&fx, &t, base, at + 8_100), "confirmed_transcript");
    assert!(named(&fx, "queue.submit_unconfirmed").is_empty(), "제출된 배달에 unconfirmed 를 냈다");
    let ev = named(&fx, "queue.submit_recovered");
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert_eq!(ev[0]["payload"]["basis"], json!("confirmed_transcript"));
}

/// ★(codex 1R QPS-3) 쓰기 직전 거부 탐침 — 관측~인계~쓰기 사이에 전제가 깨지면 그 CR 을 쓰지 않는다(탐침 하나하나 뒤집는다).
#[test]
fn qps_retry_cancel_probe_refuses_on_each_broken_premise() {
    let fx = fx("qps-cancel");
    let t = swallowed_seat(&fx, P + 370);
    let c = t.inject_track.submit_check().unwrap();
    let probe = crate::governance::queue_retry_cancel_probe(&fx.daemon, &t, &c, vec!["❯".into()]);
    assert!(!probe(), "전제가 그대로면 쓴다");
    fx.daemon.paused.store(true, Ordering::SeqCst);
    assert!(probe(), "인계 뒤 kill-switch pause");
    fx.daemon.paused.store(false, Ordering::SeqCst);
    *t.last_human_input.lock().unwrap() = Some(Instant::now());
    assert!(probe(), "인계 뒤 사람 입력");
    *t.last_human_input.lock().unwrap() = None;
    t.agent_epoch.fetch_add(1, Ordering::AcqRel);
    assert!(probe(), "인계 뒤 에이전트 세대 바뀜(다른 프로세스)");
    t.agent_epoch.fetch_sub(1, Ordering::AcqRel);
    t.conversation_epoch.fetch_add(1, Ordering::AcqRel);
    assert!(probe(), "인계 뒤 대화 세대 바뀜(/clear 등)");
    t.conversation_epoch.fetch_sub(1, Ordering::AcqRel);
    assert!(!probe(), "되돌리면 다시 쓴다");
    paint_empty_prompt(&t);
    assert!(probe(), "입력줄이 더는 그 본문이 아니다(이미 제출됐거나 지워졌다)");
    paint_folded_own(&t);
    assert!(!probe(), "되돌리면 다시 쓴다(2)");
    // ★(codex 2R) 인계 뒤 승인 대기가 섰다(화면은 아직 우리 본문) — 보류 탐침은 화면 창만 보므로 이 탐침이 막아야 한다.
    fx.daemon.push_feed_notification("approval", "claude 승인 대기 감지", "Do you want to proceed?", Some(t.id));
    assert!(probe(), "인계 뒤 승인 대기");
    for id in fx.daemon.pending_daemon_approvals(t.id) {
        let _ = fx.daemon.resolve_feed_item(&id, "allow");
    }
    assert!(fx.daemon.pending_daemon_approvals(t.id).is_empty(), "전제: 승인 대기 해소");
    assert!(!probe(), "되돌리면 다시 쓴다(3)");
    // ★(codex 2R) 이 CR 을 허가한 기록이 닫혔다(포기·기록 확인 등) — 이미 인계한 CR 도 쓰지 않는다.
    let gone = t.inject_track.take_submit_check_if(c.armed_at);
    assert!(gone.is_some());
    assert!(probe(), "기록이 닫힌 뒤의 CR");
    // 새 배달이 기록을 덮어써도(다른 armed_at) 옛 CR 은 쓰지 않는다.
    std::thread::sleep(Duration::from_millis(2));
    crate::governance::arm_queue_submit_check(&t, QPS_BODY, Some(99), "q-test.next", "send", false, None);
    assert!(probe(), "다른 기록으로 바뀐 뒤의 옛 CR");
    t.inject_track.note_body("다른 기계 본문", None);
    assert!(probe(), "인계 뒤 새 기계 본문");
}

/// ★(codex 2R·3R) writer 결합 검체의 장벽 — 실제 `queue_retry_cancel_probe` 를 감싸 writer 가 **탐침을 부르는 순간** 알리고, 시험이 놓아 줄 때까지
/// 그 자리에서 기다리게 한다(순서 = 채널 · sleep 에 맡기지 않는다). 놓인 뒤 실제 탐침을 그대로 위임 실행한다.
fn barrier_refuse(
    inner: crate::state::SafetyProbe,
) -> (crate::state::SafetyProbe, std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
    let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
    let (resume_tx, resume_rx) = std::sync::mpsc::channel::<()>();
    let (entered_tx, resume_rx) = (std::sync::Mutex::new(entered_tx), std::sync::Mutex::new(resume_rx));
    let probe: crate::state::SafetyProbe = Arc::new(move || {
        let _ = entered_tx.lock().unwrap().send(());
        // 상한 — 시험이 실패해도 writer 스레드를 영구히 붙잡지 않는다(놓이지 않으면 쓰지 않는 쪽).
        if resume_rx.lock().unwrap().recv_timeout(Duration::from_secs(5)).is_err() {
            return true;
        }
        inner()
    });
    (probe, entered_rx, resume_tx)
}

/// 살아 있는 기록·우리 본문 화면에서 재전송 CR 을 실제 writer 에 인계하고, writer 가 탐침에 들어온 순간 `between` 을 실행한 뒤 놓아 준다.
/// 반환 = (쓴 바이트 요청 수 변화, 소비 뒤 관측).
fn hand_retry_and_mutate_mid_flight(fx: &Fx, t: &Arc<Surface>, between: impl FnOnce()) -> (u64, crate::state::SubmitSettleObs) {
    let c = t.inject_track.submit_check().expect("전제: 살아 있는 기록");
    let inner = crate::governance::queue_retry_cancel_probe(&fx.daemon, t, &c, vec!["❯".into()]);
    assert!(!inner(), "전제: 인계 시점에는 쓸 수 있다(조기 거부 위양성 배제)");
    let (refuse, entered, resume) = barrier_refuse(inner);
    let w0 = t.inject_track.wrote();
    t.inject_track.submit_handed();
    assert!(
        t.write_tx
            .try_send(crate::state::WriteReq::SubmitAfterGap { bytes: b"\r".to_vec(), min_gap_ms: 0, withhold: None, refuse: Some(refuse) })
            .is_ok(),
        "인계"
    );
    entered.recv_timeout(Duration::from_secs(5)).expect("writer 가 탐침에 들어왔다");
    between();
    resume.send(()).expect("놓아 줌");
    let o = wait_submit_consumed(t);
    (t.inject_track.wrote() - w0, o)
}

/// ★(codex 2R R2-2 · 3R) 인계 → writer 가 탐침에서 대기 → 그 사이 기록이 닫힘(포기·기록 확인) → 재개: 그 CR 은 쓰이지 않고 보류 기록도 없다.
#[test]
fn qps_handed_retry_cr_not_written_after_record_closed() {
    let fx = fx("qps-closed-handed");
    let t = swallowed_seat(&fx, P + 380);
    let armed_at = t.inject_track.submit_check().unwrap().armed_at;
    let (wrote, o) = hand_retry_and_mutate_mid_flight(&fx, &t, || {
        assert!(t.inject_track.take_submit_check_if(armed_at).is_some(), "인계 뒤 기록 닫힘");
    });
    assert_eq!(wrote, 0, "닫힌 기록의 CR 을 썼다");
    assert_eq!(o.since_written_ms, None, "{o:?}");
    assert!(t.inject_track.withheld().is_none(), "거부는 보류 기록을 세우지 않는다");
}

/// ★(codex 2R R2-3 · 3R) 인계 → writer 대기 → 그 사이 승인 대기만 섬(화면은 여전히 우리 본문 · 보류 탐침이 못 보는 꼴) → 재개: CR 0 · 보류 기록 0.
#[test]
fn qps_handed_retry_cr_not_written_after_approval_rose() {
    let fx = fx("qps-approval-handed");
    let t = swallowed_seat(&fx, P + 390);
    let (wrote, o) = hand_retry_and_mutate_mid_flight(&fx, &t, || {
        fx.daemon.push_feed_notification("approval", "claude 승인 대기 감지", "Do you want to proceed?", Some(t.id));
        assert!(!fx.daemon.pending_daemon_approvals(t.id).is_empty(), "인계 뒤 승인 대기");
    });
    assert_eq!(wrote, 0, "승인 대기 위에 CR 을 썼다 — 오승인");
    assert_eq!(o.since_written_ms, None, "{o:?}");
    assert!(t.inject_track.withheld().is_none(), "거부는 보류 기록을 세우지 않는다");
}

/// 양성 대조(같은 전제 · 같은 장벽): 그 사이 아무것도 바뀌지 않으면 실제 writer 가 CR 을 쓴다 — 위 두 검체가 조기 거부로 초록이 된 것이 아님.
#[test]
fn qps_handed_retry_cr_written_when_nothing_changed() {
    let fx = fx("qps-handed-positive");
    let t = swallowed_seat(&fx, P + 400);
    let (wrote, o) = hand_retry_and_mutate_mid_flight(&fx, &t, || {});
    assert_eq!(wrote, 1, "전제가 그대로인데 쓰지 않았다");
    assert!(o.since_written_ms.is_some(), "{o:?}");
}

/// 배선: 실제 큐 배달(강제 배달 경로 = 같은 결판)이 Return 을 쓰면 제출 확인 기록이 선다.
#[test]
fn qps_queue_delivery_arms_submit_check() {
    let fx = fx("qps-arm");
    let t = agent_pane_settled(&fx, "worker-1", P + 350);
    // 좌석 판정이 끝난 에이전트 좌석(watchdog 틱이 찍는 값) — 생성 직후 첫 틱 전 보류(seat_unknown)를 넘긴다.
    t.seat_cache.store(crate::governance::SeatState::Occupied.as_u8(), Ordering::Relaxed);
    paint_empty_prompt(&t);
    let r = rpc(&fx, None, "surface.send_text", json!({"surface_id": t.id, "text": QPS_BODY, "queued": true, "from": "surface:99"}));
    assert_eq!(r["ok"], json!(true), "{r}");
    let id = t.pending_queue.lock().unwrap().front().map(|e| e.id.clone()).expect("enqueued");
    let fd = crate::governance::force_deliver_entry(&fx.daemon, &t, Some(&id), false);
    let fd_dbg = format!("{:?}", fd.as_ref().err());
    let deadline = Instant::now() + Duration::from_secs(5);
    while named(&fx, "queue.delivered").is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(named(&fx, "queue.delivered").len(), 1, "전제: 배달됐다 · 강제 배달 거부={fd_dbg}");
    let c = t.inject_track.submit_check().expect("Return 을 쓴 큐 배달이 제출 확인 기록을 세웠다");
    assert_eq!(c.entry_id, id);
    assert_eq!(c.tries, 0);
}

// ═══════════ ★(1.1.16 · TICKET=cysr-1116-backlog · HANDOFF 1115-r2 §4-3 선택지 B) agy 좌석 문 × 큐 Return 재전송 ═══════════
//
// 【무엇】 agy 문은 「적재 뒤 문이 닫혔으면 배달하지 않는다」(배달 직전 재판정 `drop_agy_door_closed`)인데, 큐 배달 수리가 더한
// 데몬 내부 쓰기(먹힌 Return 재전송 · `recheck_queue_submit_one` 의 Resend → `SubmitAfterGap`)는 그 재판정을 지나지 않았다.
// 문이 열린 동안 배달된 기계 본문의 Return 이 먹히고 ~35초 안에 문이 닫히면, 닫힌 문의 agy 좌석에 데몬이 Return 을 한 번 더 썼다
// (1.1.15 의 알려진 한계 · 관측 = 출하 gemini 어댑터 · 마커 `>` · `resent` · PTY 쓰기 +1). 사람 자판 출처(`send_human`)는 문이
// 닫혀도 배달되는 설계라 그 Return 재전송은 문 정책과 어긋나지 않는다(그대로 둔다).

/// 큐 결판이 막 Return 을 쓴 **agy 좌석**(출하 gemini 어댑터 = agy) — 기계 본문 기록 + 제출 확인 기록 + 입력줄에 접힘 잔여.
fn agy_swallowed_seat(fx: &Fx, pid: u32, origin: &str) -> Arc<Surface> {
    let t = agent_pane_settled(fx, "worker-1", pid);
    *t.agent_meta.lock().unwrap() = Some(("gemini".into(), "agy".into()));
    t.inject_track.note_body(QPS_BODY, None);
    crate::governance::arm_queue_submit_check(&t, QPS_BODY, Some(99), "q-agy.1", origin, false, None);
    assert!(t.inject_track.submit_check().is_some(), "전제: 기록이 섰다");
    paint_folded_agy(&t);
    t
}

/// agy(gemini 어댑터) 입력줄 = 우리 본문의 접힘 자리표시 — 마커 `>`(§4-3 관측 꼴).
fn paint_folded_agy(t: &Arc<Surface>) {
    paint(t, &["────────", "> [Pasted text #9 +3 lines] ", "────────"], 1, 40);
}

/// 적색→녹색(§4-3 재현): 닫힌 문의 agy 좌석 · 기계 출처 배달의 먹힌 Return — 재검사 틱이 Return 을 다시 쓰지 않고 기록을 닫는다.
/// 종전: 2.1초 틱 = `resent` · PTY 쓰기 +1 · `queue.submit_retried` 1건.
#[test]
fn b16_agy_door_closed_machine_retry_is_not_written() {
    if cys::agy_door::door_open() {
        eprintln!("건너뜀: 이 HOME 에서는 agy 좌석 문이 열려 있다(시험은 닫힌 문 전제 · 격리 HOME 에서 돌릴 것)");
        return;
    }
    let fx = fx("b16-agy-machine");
    let t = agy_swallowed_seat(&fx, P + 500, "send");
    assert!(crate::handlers::agy_door_seat_closed(&t), "전제: 닫힌 문의 agy 좌석");
    let w0 = t.inject_track.wrote();
    let base = Instant::now();
    let step = step_at(&fx, &t, base, 2_100);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(t.inject_track.wrote() - w0, 0, "닫힌 문의 agy 좌석에 기계 배달의 Return 을 다시 썼다(step={step})");
    assert_eq!(step, "agy_door_closed", "재검사 처분");
    assert!(named(&fx, "queue.submit_retried").is_empty(), "재전송 이벤트가 났다");
    assert!(t.inject_track.submit_check().is_none(), "기록을 닫아야 한다(다음 틱에도 쓰지 않음)");
    for k in 0..3 {
        assert_eq!(step_at(&fx, &t, base, 6_200 + k * 8_000), "none");
    }
    assert_eq!(t.inject_track.wrote() - w0, 0);
}

/// 음성 대조: 사람 자판 출처(`send_human`)는 문이 닫혀도 배달되는 설계 — 그 먹힌 Return 은 종전처럼 다시 쓴다(문 정책 그대로).
#[test]
fn b16_agy_door_closed_human_retry_still_written() {
    if cys::agy_door::door_open() {
        eprintln!("건너뜀: 이 HOME 에서는 agy 좌석 문이 열려 있다(격리 HOME 에서 돌릴 것)");
        return;
    }
    let fx = fx("b16-agy-human");
    let t = agy_swallowed_seat(&fx, P + 510, crate::governance::AGY_ORIGIN_HUMAN);
    assert!(crate::handlers::agy_door_seat_closed(&t), "전제: 닫힌 문의 agy 좌석");
    let w0 = t.inject_track.wrote();
    assert_eq!(step_at(&fx, &t, Instant::now(), 2_100), "resent", "사람 자판 배달의 먹힌 Return 은 다시 쓴다");
    let o = wait_submit_consumed(&t);
    assert!(o.since_written_ms.is_some(), "{o:?}");
    assert_eq!(t.inject_track.wrote() - w0, 1);
    assert_eq!(named(&fx, "queue.submit_retried").len(), 1);
}

/// 기동 줄 출처(`send_agent_launch`): 본문이 agy 기동 줄이면 agy 가 아닌 좌석이라도 닫힌 문에서 재전송 0(배달 직전 재판정 ⑵와 같은 규칙) ·
/// agy 가 아닌 기동 줄은 그대로(문과 무관).
#[test]
fn b16_agy_launch_line_retry_follows_door_rule() {
    if cys::agy_door::door_open() {
        eprintln!("건너뜀: 이 HOME 에서는 agy 좌석 문이 열려 있다(격리 HOME 에서 돌릴 것)");
        return;
    }
    let fx = fx("b16-agy-launch");
    for (pid, body, refused) in [(P + 520, "agy --yolo", true), (P + 521, "claude --continue", false)] {
        let t = agent_pane_settled(&fx, "worker-1", pid);
        assert!(!crate::handlers::agy_door_seat_closed(&t), "전제: agy 좌석이 아니다");
        t.inject_track.note_body(body, None);
        let e = fx.daemon.next_queue_entry(body.into(), None, crate::governance::AGY_ORIGIN_LAUNCH);
        let flag = crate::governance::delivery_has_agy_launch_line(&[e]);
        assert_eq!(flag, refused, "{body}");
        crate::governance::arm_queue_submit_check(&t, body, None, "q-launch", crate::governance::AGY_ORIGIN_LAUNCH, flag, None);
        let c = t.inject_track.submit_check().expect("기록");
        assert_eq!(crate::governance::agy_door_refuses_submit_retry(&t, &c), refused, "{body}");
        let step = step_at(&fx, &t, Instant::now(), 2_100);
        assert_eq!(step == "agy_door_closed", refused, "{body}: step={step}");
    }
}

/// ★(전문가 몫 · §4-3 ⑵ 쓰는 중 닫힘) 인계 → writer 가 거부 탐침에서 대기 → 그 사이 그 좌석이 「닫힌 문의 agy 좌석」이 됨 → 재개: CR 0 · 보류 기록 0.
/// (문 파일은 HOME 아래 프로세스 전역이라 시험 안에서 여닫지 않는다 — 같은 판정 `agy_door_seat_closed` 를 좌석 메타가 바뀌는 쪽으로 뒤집는다.
/// 쓰기 직전 탐침이 문 판정을 **그 순간** 다시 읽는지가 고정 대상이다.) 사람 자판 출처는 같은 뒤집기에서도 쓴다.
#[test]
fn b16_agy_door_closing_mid_flight_cancels_machine_retry_cr() {
    if cys::agy_door::door_open() {
        eprintln!("건너뜀: 이 HOME 에서는 agy 좌석 문이 열려 있다(격리 HOME 에서 돌릴 것)");
        return;
    }
    let fx = fx("b16-agy-midflight");
    for (pid, origin, want) in [(P + 530, "send", 0u64), (P + 531, crate::governance::AGY_ORIGIN_HUMAN, 1)] {
        let t = agent_pane_settled(&fx, "worker-1", pid);
        t.inject_track.note_body(QPS_BODY, None);
        crate::governance::arm_queue_submit_check(&t, QPS_BODY, Some(99), "q-mid", origin, false, None);
        paint_folded_own(&t);
        assert!(!crate::handlers::agy_door_seat_closed(&t), "전제: 인계 시점에는 문 밖 좌석");
        let (wrote, o) = hand_retry_and_mutate_mid_flight(&fx, &t, || {
            *t.agent_meta.lock().unwrap() = Some(("gemini".into(), "agy".into()));
            assert!(crate::handlers::agy_door_seat_closed(&t), "인계 뒤 닫힌 문의 agy 좌석");
        });
        assert_eq!(wrote, want, "origin={origin}: {o:?}");
        assert!(t.inject_track.withheld().is_none(), "거부는 보류 기록을 세우지 않는다");
    }
}

// ═══════════ ★(1.1.16 · TICKET=cysr-1116-backlog 범위 추가 master#4f5897d7) 원자 제출의 Enter 직전 승인 재판정 ═══════════
//
// 【무엇】 조각 0.5 실측(SLICE-0.5-MEASURE-RESULT.md M2-c · 설계에 돌려줄 숫자 2·3): `clear_first + refuse_on_approval` 원자 제출
// (앱 send_input 과 같은 사람 표지 요청)은 **쓰기 전** 한 번만 승인 화면을 봤다 — 쓰는 도중(보낸 뒤 0.15·0.45·0.6초) 뜬 승인 창에
// Ctrl-U·붙여넣기·**Enter** 까지 들어갔다(3/3 · 남는 창 ≈0.73~0.84초). 고침 = CR 바로 앞에서 같은 술어(`seat_approval_pending` =
// 쓰기 직전 화면 판정 ∨ feed 승인 대기 항목)로 다시 보고, 창이면 CR 을 쓰지 않는다.
// 시각 주입 = 실측과 같은 꼴: 응답(쓰기를 기다리지 않음) 뒤 150ms 에 승인 창을 그리거나 feed 대기 항목을 세운다 — writer 는 그때
// Ctrl-U 정착(clear_settle) 중이고 CR 은 정착 + 400ms 뒤다(여유 ≥ 0.5초).

/// 앱 send_input 꼴의 원자 제출(조각 0.5 계획서 §2 공통 요청). `pid` = None 이면 pane 무귀속 호출자(= 신뢰 사람 · 앱).
fn atomic_send(fx: &Fx, pid: Option<u32>, t: &Arc<Surface>, text: &str, human: bool, refuse: bool) -> Value {
    rpc(fx, pid, "surface.send_text", json!({
        "surface_id": t.id, "text": text, "human": human, "quiet": true, "queued": false,
        "clear_first": true, "machine_origin": !human, "refuse_on_approval": refuse,
    }))
}

/// 보낸 뒤 `ms` 에 승인 창을 그린다(쓰는 도중 뜬 창 · 실측 M2-c 의 0.15초).
fn dialog_after(t: &Arc<Surface>, ms: u64) -> std::thread::JoinHandle<()> {
    let w = Arc::downgrade(t);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        if let Some(t) = w.upgrade() {
            paint(&t, &DIALOG, 1, 8);
        }
    })
}

/// 보낸 뒤 `ms` 에 feed 승인 대기 항목만 세운다(화면은 그대로) — 두 술어 중 feed 축 단독.
fn feed_after(fx: &Fx, t: &Arc<Surface>, ms: u64) -> std::thread::JoinHandle<()> {
    let (d, sid) = (Arc::downgrade(&fx.daemon), t.id);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        if let Some(d) = d.upgrade() {
            d.push_feed_notification("approval", "claude 승인 대기 감지", "Do you want to proceed?", Some(sid));
        }
    })
}

/// 원자 제출의 쓰기가 끝날 때까지(최대 4초 · 정착 + 400ms 를 넉넉히 넘김) 기다린 뒤 Return 을 썼는가(제출 CR 을 쓴 시각 표식).
fn atomic_enter_written(t: &Arc<Surface>) -> bool {
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if settle_obs(t).since_written_ms.is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// 적색→녹색(M2-c 재현 · 앱 사람 표지 원자 제출 = 종전 Inject 길): 보낸 뒤 0.15초에 승인 창 → Enter 0 · 거부 흔적
/// `input.refused_at_write`(reason `approval_screen`) · 입력줄은 비어 있지 않은 것으로 센다(뒤 배달이 이어붙지 않게).
/// 종전: Enter 1(창의 「1. Yes」 를 누른다 · 실측 3/3).
#[test]
fn b16_atomic_refuse_send_rechecks_approval_before_enter() {
    let fx = fx("b16-atomic-dialog");
    let t = agent_pane_settled(&fx, "worker-1", P + 540);
    paint_empty_prompt(&t);
    let r = atomic_send(&fx, None, &t, "사람이 보낸 말", true, true);
    assert_eq!(r["result"]["sent"], json!(true), "전제: 쓰기 전에는 창이 없다(통과): {r}");
    // ★(1.1.16 · cysr-1116-backlog-fix-1118) 150 → 300ms: 150ms 는 Ctrl-U 정착(0.15초)이 끝나는 순간이라 이제 붙여넣기 앞 탐침의 몫이다
    //   (그 단계는 `b16_fix::b16fix_human_refuse_before_paste`). 이 검체는 붙여넣기 뒤·Enter 앞에 뜬 창 = Enter 앞 탐침을 고정한다.
    dialog_after(&t, 300).join().unwrap();
    assert!(!atomic_enter_written(&t), "쓰는 도중 뜬 승인 창에 Enter 를 썼다 — 오승인(M2-c)");
    let refused = named(&fx, "input.refused_at_write");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0]["payload"]["reason"], json!(cys::ERR_APPROVAL_SCREEN));
    assert!(counts(&t).0 > 0, "입력줄에 본문이 남았는데 빈 줄로 셌다");
}

/// 두 술어 중 feed 축 단독(화면은 승인 창 꼴이 아님 · 대기 항목만 섬 — 실측 M2-주 「술어가 다르다」) → 역시 Enter 0.
#[test]
fn b16_atomic_refuse_send_sees_feed_pending_before_enter() {
    let fx = fx("b16-atomic-feed");
    let t = agent_pane_settled(&fx, "worker-1", P + 550);
    paint_empty_prompt(&t);
    let r = atomic_send(&fx, None, &t, "사람이 보낸 말", true, true);
    assert_eq!(r["result"]["sent"], json!(true), "{r}");
    feed_after(&fx, &t, 150).join().unwrap();
    assert!(!atomic_enter_written(&t), "feed 승인 대기 항목이 선 뒤 Enter 를 썼다");
    assert_eq!(named(&fx, "input.refused_at_write").len(), 1);
}

/// 같은 고침의 에이전트 작업 길(기계 표지 `clear_first + refuse_on_approval` = OwnedClear · SubmitRefuse) — Submit 재검 순간 창이
/// 서면(좌석 증명이 그 순간 그림) Enter 0 · 부분 결판 사유 `submit_refused:approval_screen` · 본문은 바이트대로 센다.
#[test]
fn b16_atomic_refuse_machine_job_rechecks_approval_before_enter() {
    let fx = fx("b16-atomic-job");
    let t = agent_pane_settled(&fx, "worker-1", P + 570);
    let _x = pane(&fx, "worker-2", P + 571);
    paint_empty_prompt(&t);
    paint_at_submit(&t, &DIALOG, 1, 8);
    let r = atomic_send(&fx, Some(P + 571), &t, "/clear", false, true);
    assert_eq!(r["result"]["sent"], json!(true), "{r}");
    assert!(!atomic_enter_written(&t), "에이전트 작업 길에서 창 위에 Enter 를 썼다");
    let partial = named(&fx, "surface.write_partial");
    assert_eq!(partial.len(), 1, "{partial:?}");
    assert!(partial[0]["payload"]["reason"].as_str().unwrap_or("").ends_with("submit_refused:approval_screen"), "{partial:?}");
    assert_eq!(partial[0]["payload"]["submitted"], json!(false));
    assert!(counts(&t).0 > 0, "본문이 입력줄에 남은 것으로 세지 않았다");
}

/// 정상 경로(승인 창 없음): Enter 그대로 1 · 거부 흔적 0 · 입력줄 계수 0. 그리고 `refuse_on_approval` 을 싣지 않은 원자 제출은
/// 창이 떠도 종전 그대로(이 고침은 「창이면 쓰지 마라」를 요구한 호출자에게만 건다).
#[test]
fn b16_atomic_send_unchanged_without_dialog_or_refuse_flag() {
    let fx = fx("b16-atomic-normal");
    let t = agent_pane_settled(&fx, "worker-1", P + 560);
    paint_empty_prompt(&t);
    let r = atomic_send(&fx, None, &t, "사람이 보낸 말", true, true);
    assert_eq!(r["result"]["sent"], json!(true), "{r}");
    assert!(atomic_enter_written(&t), "창이 없는데 Enter 를 쓰지 않았다");
    assert_eq!(counts(&t).0, 0);
    assert!(named(&fx, "input.refused_at_write").is_empty());
    let u = agent_pane_settled(&fx, "worker-2", P + 561);
    paint_empty_prompt(&u);
    let r = atomic_send(&fx, None, &u, "옵션 없는 원자 제출", true, false);
    assert_eq!(r["result"]["sent"], json!(true), "{r}");
    dialog_after(&u, 150).join().unwrap();
    assert!(atomic_enter_written(&u), "refuse_on_approval 없는 원자 제출의 동작이 바뀌었다");
}

/// ★(codex 1R major 2) 기동 줄 판정은 **항목 원문마다** — 다이제스트 본문(`[큐 다이제스트 …]`·`[1/2]` 머리·발신 라벨)으로 판정하지 않는다:
/// ⑴ 발신 라벨이 「agy」 여도 원문이 agy 가 아니면 거짓(다이제스트 본문은 라벨 낱말 때문에 참이 된다) ⑵ 병합된 둘째 항목이 agy 기동 줄이면 참
/// ⑶ 기동 줄 출처가 아닌 항목은 원문이 agy 여도 이 판정 밖(배달 직전 재판정 ⑵와 같은 경계 — 그 항목은 좌석 축이 맡는다).
#[test]
fn b16_launch_line_is_judged_per_entry_not_on_digest() {
    let fx = fx("b16-launch-entry");
    let l = crate::governance::AGY_ORIGIN_LAUNCH;
    let entry = |t: &str, from: Option<&str>, o: &str| fx.daemon.next_queue_entry(t.into(), from.map(|f| f.to_string()), o);
    let labeled = [entry("claude --continue", Some("agy"), l), entry("claude --resume", Some("agy"), l)];
    assert!(!crate::governance::delivery_has_agy_launch_line(&labeled), "발신 라벨 낱말로 정상 기동 줄을 agy 로 봤다");
    let digest = crate::governance::render_queue_digest(Some("agy"), &labeled.iter().map(|e| e.text.clone()).collect::<Vec<_>>());
    assert!(cys::agy_door::launch_refusal_with("", Some(&digest), false).is_some(),
            "전제(종전 결함 재현): 다이제스트 본문으로 판정하면 라벨 때문에 agy 로 본다: {digest}");
    let second = [entry("claude --continue", Some("surface:9"), l), entry("agy --yolo", Some("surface:9"), l)];
    assert!(crate::governance::delivery_has_agy_launch_line(&second), "병합된 둘째 항목의 agy 기동 줄을 놓쳤다");
    assert!(!crate::governance::delivery_has_agy_launch_line(&[entry("agy --yolo", None, "send")]), "기동 줄 출처가 아닌 항목");
}

/// 입력줄은 우리 본문(접힘)이고 커서도 거기인데 그 **아래**에 승인 창이 그려진 화면 — 재전송의 거부 탐침(입력 블록 = 우리 본문)은 통과하고
/// 보류 탐침(창 서명)은 걸린다(codex 1R major 1 의 창 · 실측: refuse=false · withhold=true).
fn paint_own_with_dialog_below(t: &Arc<Surface>) {
    paint(t, &["────────", "❯ [Pasted text #9 +3 lines] ", "────────", "Do you want to proceed?", "❯ 1. Yes", "  2. No"], 1, 40);
}

/// ★(codex 1R major 1) 기계 출처 큐 재전송의 CR 이 창에 **보류**된 뒤 문이 닫히면, 창이 사라져도 재제출 틱이 그 CR 을 쓰지 않는다
/// (보류 기록이 agy 문 문맥을 이어받는다 · 사유 `agy_door_closed`). 대조 = 사람 자판 출처는 종전처럼 재제출.
/// 문 파일은 프로세스 전역이라 여닫지 않고 같은 판정(`agy_door_seat_closed`)을 좌석 메타로 뒤집는다(문 닫힘 = 격리 HOME 기본).
/// writer 는 앞선 400ms 지연 쓰기(빈 바이트)로 붙잡아 두고 그 사이 창을 그린다 — 재전송 CR 의 탐침이 그 화면을 본다(순서 결정론).
#[test]
fn b16_withheld_queue_retry_cr_not_resubmitted_after_agy_door_closed() {
    if cys::agy_door::door_open() {
        eprintln!("건너뜀: 이 HOME 에서는 agy 좌석 문이 열려 있다(격리 HOME 에서 돌릴 것)");
        return;
    }
    let fx = fx("b16-withheld-agy");
    for (pid, origin, resubmitted) in [(P + 580, "send", false), (P + 582, crate::governance::AGY_ORIGIN_HUMAN, true)] {
        let t = agent_pane_settled(&fx, "worker-1", pid);
        t.inject_track.note_body(QPS_BODY, None);
        crate::governance::arm_queue_submit_check(&t, QPS_BODY, Some(99), "q-wh", origin, false, None);
        paint_folded_own(&t);
        t.write_tx.try_send(crate::state::WriteReq::DataAfter { bytes: Vec::new(), delay_ms: 400 }).expect("writer 붙잡기");
        assert_eq!(step_at(&fx, &t, Instant::now(), 2_100), "resent", "origin={origin}");
        paint_own_with_dialog_below(&t);
        let o = wait_submit_consumed(&t);
        assert_eq!(o.since_written_ms, None, "전제: 창 위 재전송 CR 은 보류: {o:?}");
        let w = t.inject_track.withheld().expect("전제: 보류 기록");
        assert_eq!(w.agy_launch_line, (origin == "send").then_some(false), "보류 기록이 agy 문 문맥을 이어받지 않았다 origin={origin}");
        // 그 뒤 문이 닫힘(= 닫힌 문의 agy 좌석) · 창이 사라지고 입력줄은 그 본문 그대로.
        *t.agent_meta.lock().unwrap() = Some(("gemini".into(), "agy".into()));
        paint_folded_agy(&t);
        crate::governance::resubmit_withheld_submits(&fx.daemon);
        let wrote = atomic_enter_written(&t);
        assert_eq!(wrote, resubmitted, "origin={origin}: 닫힌 문 뒤 재제출 CR 쓰기 여부");
        if !resubmitted {
            let ev = named(&fx, "queue.submit_withheld_dropped");
            assert!(ev.iter().any(|e| e["payload"]["reason"] == json!("agy_door_closed")), "{ev:?}");
            assert!(t.inject_track.withheld().is_none());
        }
    }
}

/// ★(codex 1R major 1 · 쓰기 직전) 재제출 틱이 CR 을 인계한 **뒤** 문이 닫히면(writer 는 앞선 지연 쓰기로 붙잡힘) 그 CR 은 쓰이지 않는다.
#[test]
fn b16_resubmitted_cr_refused_when_agy_door_closes_mid_flight() {
    if cys::agy_door::door_open() {
        eprintln!("건너뜀: 이 HOME 에서는 agy 좌석 문이 열려 있다(격리 HOME 에서 돌릴 것)");
        return;
    }
    let fx = fx("b16-resubmit-mid");
    let t = agent_pane_settled(&fx, "worker-1", P + 590);
    t.inject_track.note_body(QPS_BODY, None);
    crate::governance::arm_queue_submit_check(&t, QPS_BODY, Some(99), "q-rm", "send", false, None);
    paint_folded_own(&t);
    t.write_tx.try_send(crate::state::WriteReq::DataAfter { bytes: Vec::new(), delay_ms: 400 }).expect("writer 붙잡기");
    assert_eq!(step_at(&fx, &t, Instant::now(), 2_100), "resent");
    paint_own_with_dialog_below(&t);
    assert_eq!(wait_submit_consumed(&t).since_written_ms, None, "전제: 보류");
    assert_eq!(t.inject_track.withheld().and_then(|w| w.agy_launch_line), Some(false));
    paint_folded_own(&t); // 창이 닫힘 · 아직 문 밖 좌석 → 재제출 틱이 CR 을 인계한다
    t.write_tx.try_send(crate::state::WriteReq::DataAfter { bytes: Vec::new(), delay_ms: 400 }).expect("writer 붙잡기 2");
    crate::governance::resubmit_withheld_submits(&fx.daemon);
    assert_eq!(named(&fx, "queue.submit_resubmitted").len(), 1, "전제: 재제출 인계");
    *t.agent_meta.lock().unwrap() = Some(("gemini".into(), "agy".into())); // 인계 뒤 문 닫힘
    assert!(!atomic_enter_written(&t), "인계 뒤 닫힌 문의 agy 좌석에 재제출 CR 을 썼다");
}

/// ★(codex 2R major 1 잔여) 같은 본문의 일반 Return 보류(문맥 없음)가 기계 큐 재전송 보류의 agy 문맥을 지우지 않는다 · 새 본문은 이어받지 않는다.
#[test]
fn b16_plain_withhold_keeps_agy_context_of_same_body() {
    let fx = fx("b16-keep-agy");
    let t = agent_pane_settled(&fx, "worker-1", P + 600);
    t.inject_track.note_body(QPS_BODY, None);
    paint_own_with_dialog_below(&t);
    let m = vec!["❯".to_string()];
    assert!(crate::governance::submit_cr_withhold_probe_agy(&fx.daemon, &t, m.clone(), "queue_submit_retry", None, Some(false))());
    assert!(crate::governance::submit_cr_withhold_probe(&fx.daemon, &t, m.clone(), "machine_body", None)(), "전제: 일반 보류도 걸린다");
    assert_eq!(t.inject_track.withheld().and_then(|w| w.agy_launch_line), Some(false), "일반 보류가 agy 문맥을 지웠다");
    t.inject_track.note_body("다른 기계 본문", None);
    assert!(crate::governance::submit_cr_withhold_probe(&fx.daemon, &t, m, "machine_body", None)());
    assert_eq!(t.inject_track.withheld().and_then(|w| w.agy_launch_line), None, "새 본문이 옛 본문의 문맥을 이어받았다");
}

// ★(1.1.16 · TICKET=cysr-1116-backlog-fix-1118) 독립 검증 지적 재현 → 단언 시험(같은 픽스처를 쓰는 자식 모듈).
#[path = "b16_fix_tests.rs"]
mod b16_fix;

#[path = "dept_quiet_1126_tests.rs"]
mod dept_quiet_1126;

// ★(1.1.16 · TICKET=cysr-1116-backlog-fix2-1118) 재검 R1~R3 재현 → 단언 시험(같은 픽스처를 쓰는 자식 모듈).
#[path = "b16_fix2_tests.rs"]
mod b16_fix2;

// ★(1.1.24 · TICKET=cysr-1124-modalread-1223) Claude Code 2.1.356 새 창 글 — 창 판독의 놓침·헛막음 표(같은 픽스처를 쓰는 자식 모듈).
#[path = "modal_read_1124_tests.rs"]
mod modal_read_1124;

// ★(1.1.25 · TICKET=cysr-1125-modal-tail-1223) 낮은 좌석에서 윗부분이 밀려난 창 — 2.1.357 실제 화면(같은 픽스처를 쓰는 자식 모듈).
#[path = "order_note_1126_tests.rs"]
mod order_note_1126;

#[path = "modal_tail_1125_tests.rs"]
mod modal_tail_1125;

/// ★1.1.28(TICKET=cysr-flaky-1226) 보류된 본문 둘의 Return 이 **겹쳐** 올 때 — 둘 다 게이트 밖 1차 분리 판정을 지난 뒤 `input_gate` 앞에
/// 줄을 서면, 먼저 들어간 쪽이 본문+CR 을 writer 에 넘기고 게이트를 놓는 순간 다음이 들어온다. 그때 분리 판정을 다시 보지 않으면 뒤 본문이 앞
/// CR **바로 뒤**에 선다(실측 5~13ms · 규칙 80ms). 시험이 게이트를 쥐고 있다가 둘이 줄을 선 뒤 놓아 그 겹침을 **차례로** 만든다.
/// 기대 = ① 하나만 쓰이고 다른 하나는 `submit_settling` 거부(쓰기 0) ② 거부된 쪽이 `cys send-key` 처럼 Return 을 큐로 한 번 돌리면 두 본문이
/// **각각 정확히 한 번**, 제 Return 과 함께 좌석에 닿는다(잃음 0 · 두 번 0).
/// (한쪽이 늦게 와 1차 판정에서 걸려도 답은 같다 — 고친 판의 초록은 때에 기대지 않는다.)
#[cfg(unix)]
#[test]
fn overlapping_bound_returns_write_one_body_and_the_other_exactly_once_later() {
    let fx = fx("bind-race");
    crate::agent_write::set_test_sync_settle(false);
    let out = fx.dir.join("seat.bytes");
    let t = fx
        .daemon
        .create_surface(None, Some(format!("stty raw -echo; exec cat > '{}'", out.display())), None, Some("worker-1".into()), 24, 80)
        .expect("create surface");
    crate::governance::test_wait_seat_runs(&t, "cat", &[]);
    fx.daemon.surfaces.lock().unwrap().insert(t.id, t.clone());
    *t.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
    let _x = pane(&fx, "worker-2", P + 701);
    let _y = pane(&fx, "worker-3", P + 702);
    let who = [(P + 701, "M|x|AAA"), (P + 702, "M|y|BBB")];
    for (p, b) in who {
        assert_eq!(direct(&fx, Some(p), &t, b)["result"]["held"], json!("awaiting_submit"), "전제: 두 본문 다 보류");
    }
    let gate = t.input_gate.lock().unwrap();
    let ths: Vec<_> = who
        .into_iter()
        .map(|(p, _)| {
            let (d, sid) = (fx.daemon.clone(), t.id);
            std::thread::spawn(move || {
                crate::agent_write::set_test_sync_settle(false);
                let req = Request {
                    id: json!(1),
                    method: "surface.send_key".into(),
                    params: json!({"surface_id": sid, "key": "Return", "queued": false, "pair_return": true}),
                };
                let Reply::Single(r) = dispatch(&d, req, Some(p)) else { panic!("single") };
                r
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(500)); // 둘이 게이트 앞에 설 시간(모자라도 기대는 같다)
    drop(gate);
    let rs: Vec<Value> = ths.into_iter().map(|h| h.join().unwrap()).collect();
    let sent = rs.iter().position(|r| r["result"]["sent"] == json!(true));
    let held = rs.iter().position(|r| msg(r).contains("[draft_gate:submit_settling]"));
    let (Some(first), Some(second)) = (sent, held) else { panic!("앞 글의 제출 CR 바로 뒤에 다른 글을 썼다: {rs:?}") };
    assert!(msg(&rs[second]).contains(cys::MSG_TYPING_GUARD), "`cys send-key` 가 큐로 한 번 돌리는 문구: {}", rs[second]);

    // ② CLI 와 같은 걸음 — 같은 발신자의 Return 을 큐로. 되돌려 둔 본문이 그 Return 과 묶여 큐 항목 하나가 된다.
    let q = rpc(&fx, Some(who[second].0), "surface.send_key", json!({
        "surface_id": t.id, "key": "Return", "queued": true, "pair_return": true,
    }));
    assert_eq!((q["result"]["queued"].clone(), qlen(&t)), (json!(true), 1), "되돌려 둔 본문이 큐로 갔다: {q}");
    let bytes = || std::fs::read(&out).unwrap_or_default();
    let until = |n: usize| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while bytes().iter().filter(|b| **b == b'\r').count() < n && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    until(1);
    let _ = wait_submit_consumed(&t);
    assert_eq!(bytes(), format!("{}\r", who[first].1).into_bytes(), "앞 글만, 제 Return 과 함께");
    crate::agent_write::set_test_sync_settle(true);
    assert!(
        crate::governance::deliver_head_locked(&fx.daemon, &t, true, false, None, None, None, None).is_some(),
        "큐 배달"
    );
    until(2);
    let got = String::from_utf8(bytes()).unwrap();
    for (_, b) in who {
        assert_eq!(got.matches(b).count(), 1, "각 글은 정확히 한 번: {got:?}");
    }
    assert!(got.ends_with('\r') && got.matches('\r').count() == 2 && qlen(&t) == 0, "각 글에 제 Return 하나 · 큐 빔: {got:?}");
}

/// ★1.1.28(TICKET=cysr-flaky-1226 · H1) 「지금은 아님」 으로 되돌아오는 옛 글은 같은 발신자의 새 글에 밀려 사라지지 않는다.
/// ⓐ 옛 글을 꺼내 게이트 앞에 선 사이 새 글이 와 있음(되돌릴 자리 없음) ⓑ 되돌린 뒤 · 부른 쪽이 큐로 돌리기 전에 새 글이 옴 → 둘 다 옛 글은 큐로 한 번,
/// 새 글은 제 Return 을 기다린다. 대조 = 글부터 다시 보내는 쪽(`pair_return` 없음)의 옛 글과 Return 이 온 적 없는 옛 글은 종전처럼 새 글로 갈린다(두 번 배달 0).
#[cfg(unix)]
#[test]
fn refused_old_body_is_queued_not_lost_when_a_newer_body_takes_its_place() {
    let fx = fx("h1");
    let t = agent_pane(&fx, "worker-1", P + 740);
    let _x = pane(&fx, "worker-2", P + 741);
    let x = Some(P + 741);
    let q = |t: &Arc<Surface>| t.pending_queue.lock().unwrap().iter().map(|e| e.text.clone()).collect::<Vec<_>>();
    let ids = |t: &Arc<Surface>| t.submit_assoc.lock().unwrap().ids();
    let hold = |body: &str| {
        let r = direct(&fx, x, &t, body);
        assert_eq!(r["result"]["held"], json!("awaiting_submit"), "전제: 보류 {r}");
        r["result"]["request_id"].as_str().unwrap().to_string()
    };
    let key = |queued: bool, pair: bool| {
        let mut p = json!({"surface_id": t.id, "key": "Return", "queued": queued});
        if pair {
            p["pair_return"] = json!(true);
        }
        rpc(&fx, x, "surface.send_key", p)
    };
    // ⓐ
    let _old = hold("OLD-A");
    let gate = t.input_gate.lock().unwrap();
    let h = {
        let (d, sid) = (fx.daemon.clone(), t.id);
        std::thread::spawn(move || {
            crate::agent_write::set_test_sync_settle(false);
            let req = Request {
                id: json!(1),
                method: "surface.send_key".into(),
                params: json!({"surface_id": sid, "key": "Return", "queued": false, "pair_return": true}),
            };
            let Reply::Single(r) = dispatch(&d, req, Some(P + 741)) else { panic!("single") };
            r
        })
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ids(&t).is_empty() {
        assert!(Instant::now() < deadline, "전제: Return 이 옛 글을 꺼냈다");
        std::thread::sleep(Duration::from_millis(5));
    }
    let new = hold("NEW-A");
    std::thread::sleep(Duration::from_millis(300)); // 1차 판정을 지나 게이트 앞에 설 시간(모자라도 기대는 같다)
    t.inject_track.submit_handed(); // 다른 발신자의 제출이 방금 넘어갔다
    drop(gate);
    let r = h.join().unwrap();
    assert_eq!(q(&t), ["OLD-A"], "옛 글이 사라졌다: {r}");
    assert_eq!((r["result"]["queued"].clone(), r["result"]["queued_reason"].clone()), (json!(true), json!("newer_body")), "{r}");
    assert_eq!(ids(&t), [new], "새 글은 제 Return 을 기다린다");
    t.pending_queue.lock().unwrap().clear();
    // ⓑ (표식은 아직 올라 있다 = 정착 중 · 되돌린 뒤 내린다 = 정착이 끝나 새 글이 받아들여진다)
    restamp_handed(&t);
    let y = key(false, true); // 새 글(NEW-A)의 Return — 아직 정착 중이라 되돌아온다
    assert!(msg(&y).contains("[draft_gate:submit_settling]"), "전제: {y}");
    t.inject_track.submit_hand_failed();
    let new_b = hold("NEW-B");
    assert_eq!((q(&t), ids(&t)), (vec!["NEW-A".to_string()], vec![new_b]), "되돌린 글이 새 글에 밀려 사라졌다");
    let z = key(true, true); // `cys send-key` 의 큐 전환
    assert_eq!((z["result"]["queued"].clone(), q(&t)), (json!(true), vec!["NEW-A".to_string(), "NEW-B".into()]), "두 글 각각 한 번 · 온 차례");
    t.pending_queue.lock().unwrap().clear();
    // 대조 1 — 글부터 다시 보내는 쪽: 옛 글은 새 글로 갈린다(큐에 넣으면 두 번 간다).
    hold("RAW");
    t.inject_track.submit_handed();
    let y = key(false, false);
    assert!(msg(&y).contains("[draft_gate:submit_settling]"), "전제: {y}");
    t.inject_track.submit_hand_failed();
    let again = hold("RAW");
    assert_eq!((q(&t).len(), ids(&t)), (0, vec![again]));
    // 대조 2 — Return 이 온 적 없는 글도 종전 그대로 갈린다.
    let last = hold("LAST");
    assert_eq!((q(&t).len(), ids(&t)), (0, vec![last]));
}

/// ★1.1.28(TICKET=cysr-1128-delivery-fix-1226 · N2 · 90 이 찾음) 제 Return 이 거절된 뒤 큐 전환이 끝나지 못했고(큐가 참 · 부른 쪽이 죽음) 같은 이가 **글자까지 같은 글**을
/// 다시 보내면 그 글은 한 번만 간다 — 옛 글은 밀려난 것으로 끝낸다(1.1.27 과 같음). 한 글자라도 다르면 둘 다 간다.
#[cfg(unix)]
#[test]
fn the_same_text_sent_again_after_a_refused_return_goes_once() {
    let fx = fx("n2");
    let t = agent_pane(&fx, "worker-1", P + 750);
    let _x = pane(&fx, "worker-2", P + 751);
    let x = Some(P + 751);
    let q = || t.pending_queue.lock().unwrap().iter().map(|e| e.text.clone()).collect::<Vec<_>>();
    let to_queue = || rpc(&fx, x, "surface.send_key", json!({"surface_id": t.id, "key": "Return", "queued": true, "pair_return": true}));
    for (full, again, want) in [(true, "SAME\n글", vec!["SAME\n글"]), (false, "SAME\n글", vec!["SAME\n글"]), (true, "SAME\n글 ", vec!["SAME\n글", "SAME\n글 "])] {
        assert_eq!(direct(&fx, x, &t, "SAME\n글")["result"]["held"], json!("awaiting_submit"));
        t.inject_track.submit_handed(); // 다른 이의 제출이 넘어가는 중
        let r = pair_return(&fx, x, &t);
        assert!(msg(&r).contains("[draft_gate:submit_settling]"), "전제: {r}");
        if full {
            for _ in 0..100 {
                t.pending_queue.lock().unwrap().push_back(fx.daemon.next_queue_entry("fill".into(), None, "test"));
            }
            assert_eq!(to_queue()["error"]["code"], json!("queue_full"));
            t.pending_queue.lock().unwrap().clear();
        }
        t.inject_track.submit_hand_failed();
        assert_eq!(direct(&fx, x, &t, again)["result"]["held"], json!("awaiting_submit"));
        assert_eq!(to_queue()["result"]["queued"], json!(true));
        assert_eq!(q(), want, "큐가 찼던 적 {full} · 다시 보낸 글 {again:?}");
        t.pending_queue.lock().unwrap().clear();
    }
}

/// ★1.1.28(TICKET=cysr-flaky-1226 · H9) 글과 그 Return 사이에 자동 갱신 정비가 시작돼도 글을 잃지 않는다 — 보류 로그에 글까지 한 건으로 실려 정비 뒤
/// 그 글이 큐에 선다(빈 Return 0). 기다리는 글이 없는 Return 은 종전처럼 빈 항목 · 「창이면 쓰지 마라」 를 실은 Return 은 싣지 않고 그 글은 미배달로 끝난다.
#[cfg(unix)]
#[test]
fn return_during_update_quiesce_carries_its_held_body_into_the_hold_log() {
    let fx = fx("h9");
    let t = agent_pane(&fx, "worker-1", P + 750);
    let _x = pane(&fx, "worker-2", P + 751);
    let _c = pane(&fx, "worker-3", P + 752);
    let (x, c) = (Some(P + 751), Some(P + 752));
    let dir = fx.dir.join("upd");
    std::fs::create_dir_all(&dir).unwrap();
    let before = std::env::var_os("CYS_UPDATE_STATE_DIR");
    std::env::set_var("CYS_UPDATE_STATE_DIR", &dir);
    let ids = |t: &Arc<Surface>| t.submit_assoc.lock().unwrap().ids();
    for (who, body) in [(x, "REPORT"), (c, "CYCLE")] {
        assert_eq!(direct(&fx, who, &t, body)["result"]["held"], json!("awaiting_submit"), "전제");
    }
    let g = cys::update::lock::acquire(&dir, "runner").unwrap();
    let token = g.token().render();
    crate::update_hold::rpc(&fx.daemon, "update.quiesce", &json!({"txn": token, "ttl_secs": 600})).unwrap();
    let refuse = rpc(&fx, c, "surface.send_key", json!({"surface_id": t.id, "key": "Return", "refuse_on_approval": true}));
    assert_eq!((refuse["error"]["code"].clone(), ids(&t).len()), (json!("update_quiesced"), 1), "순환 지시는 싣지 않고 미배달로 끝난다(남의 글은 그대로): {refuse}");
    let r = pair_return(&fx, x, &t);
    assert_eq!((r["result"]["queued"].clone(), r["result"]["bound"].clone()), (json!(true), json!("legacy")), "{r}");
    assert!(ids(&t).is_empty(), "글이 두 곳에 있다");
    let bare = pair_return(&fx, x, &t);
    assert_eq!((bare["result"]["queued"].clone(), bare["result"].get("bound").cloned()), (json!(true), None), "{bare}");
    crate::update_hold::rpc(&fx.daemon, "update.release", &json!({"txn": token})).unwrap();
    crate::update_hold::tick(&fx.daemon);
    let q: Vec<String> = t.pending_queue.lock().unwrap().iter().map(|e| e.text.clone()).collect();
    drop(g);
    match before {
        Some(v) => std::env::set_var("CYS_UPDATE_STATE_DIR", v),
        None => std::env::remove_var("CYS_UPDATE_STATE_DIR"),
    }
    assert_eq!(q, ["REPORT", ""], "글이 사라지고 빈 Return 만 남았다");
}

/// ★1.1.28(TICKET=cysr-flaky-1226 · H5) 끝에 CR·LF 가 붙은 직접 글과 「비우고 제출」 도 제출이다 — 넘긴 뒤 첫 바이트 전에 온 다른 글은 분리 보류이고,
/// 다 쓴 뒤에도 그 제출에서 80ms 를 뗀다. 끝나면 표식은 0 으로 내려가고 보류된 글은 제 Return 으로 나간다. 사람 자판 글은 종전처럼 표식이 없다.
#[cfg(unix)]
#[test]
fn self_submitting_and_clear_first_bodies_hold_the_next_body_off_their_submit() {
    let fx = fx("h5");
    for (i, (what, params)) in [
        ("cr", json!({"text": "M|y|RAW\r"})),
        ("lf", json!({"text": "M|y|RAW\n"})),
        ("clear", json!({"text": "M|y|CLR", "clear_first": true})),
    ]
    .into_iter()
    .enumerate()
    {
        let base = P + 760 + 10 * i as u32;
        let t = agent_pane(&fx, &format!("worker-{}", 10 + i), base);
        let _x = pane(&fx, &format!("worker-{}", 20 + i), base + 1);
        let _y = pane(&fx, &format!("worker-{}", 30 + i), base + 2);
        let w = CrLatch::install(&t, CrLatch { before_first_byte: true, ..Default::default() });
        crate::agent_write::set_test_sync_settle(false);
        let mut p = params;
        p["surface_id"] = json!(t.id);
        p["queued"] = json!(false);
        let r = rpc(&fx, Some(base + 2), "surface.send_text", p);
        assert_eq!(r["result"]["sent"], json!(true), "{what}: 전제 {r}");
        assert_eq!(t.inject_track.submit_pending_raw(), 1, "{what}: 넘긴 제출에 표식이 없다");
        restamp_handed(&t);
        let b = direct(&fx, Some(base + 1), &t, "M|x|AAA");
        assert!(msg(&b).contains("[draft_gate:submit_settling]"), "{what}: 넘긴 제출 바로 뒤에 다른 글을 받았다: {b}");
        w.release();
        let deadline = Instant::now() + Duration::from_secs(20);
        while t.inject_track.submit_pending_raw() != 0 || t.write_tx.gate().pending() != 0 {
            assert!(Instant::now() < deadline, "{what}: 표식이 남았다");
            std::thread::yield_now();
        }
        let o = settle_obs(&t);
        assert!(o.since_written_ms.is_some(), "{what}: 제출을 쓴 시각이 없다 = 바로 뒤 글이 붙는다: {o:?}");
        crate::agent_write::set_test_sync_settle(true);
    }
}

/// ★1.1.28(TICKET=cysr-flaky-1226 · S2) 넘기지 못한 제출은 시각도 되돌린다 — 끝나지 못하고 남은 묵은 표식(2초 상한으로 무시되던 것)이 되살아나 다음 글을
/// 더 붙들지 않는다. 바로 실패한 직접 인계 · 돌지 못하고 버려진 데몬 작업 둘 다. 실패 뒤에 다른 인계가 있었으면 그 시각은 건드리지 않는다.
#[cfg(unix)]
#[test]
fn a_failed_hand_off_does_not_refresh_an_orphaned_mark() {
    use crate::agent_write::{AgentJob, Plan, Request as W};
    let fx = fx("s2");
    let t = agent_pane(&fx, "worker-1", P + 790);
    let make = |n: &str| t.marked_submit_job(AgentJob {
        attempt: None, request: W::new(n.into(), t.id, "test", "sha".into()), plan: Plan::raw("X").with_submit(1, 0), proof: t.agent_proof(),
        journal: None, resume: None, settle: None, guard: None, note_body: false, body_owner: None,
    });
    let k = &t.inject_track;
    k.submit_handed(); // 끝나지 못하고 남을 표식
    let t0 = crate::state::settle_mono_ms();
    let stale = |what: &str| {
        let o = k.submit_settle_obs(t0 + 2_010, 2_000);
        assert!(!o.inflight && o.pending == 0, "{what}: 묵은 표식이 되살아났다 {o:?}");
    };
    stale("전제");
    std::thread::sleep(Duration::from_millis(60));
    k.submit_handed();
    k.submit_hand_failed();
    stale("바로 실패한 인계");
    drop(make("never-ran"));
    stale("돌지 못한 작업");
    let a = make("dropped-late");
    std::thread::sleep(Duration::from_millis(5));
    k.submit_handed(); // 그 뒤의 산 인계
    drop(a);
    let o = k.submit_settle_obs(t0 + 2_010, 2_000);
    assert!(o.inflight && o.pending == 2, "뒤 인계의 시각을 지웠다: {o:?}");
}

/// ★1.1.28(TICKET=cysr-flaky-1226) 큐 배달을 넘긴 **뒤 첫 바이트 전**에 온 다른 발신자의 Return — 큐 글의 Return 이 곧 써지므로 그 본문은 분리 보류다.
/// 종전에는 「진행 중」 표식이 첫 바이트에서야 올라 그 틈(원장 fsync 동안)의 본문이 큐 글의 Return 바로 뒤에 섰다. 걸쇠가 writer 를 첫 바이트 앞에
/// 세워 그 틈을 붙든다. 배달이 끝나면 표식이 내려가고 같은 본문이 제 Return 으로 통과한다(보류가 남지 않는다).
#[cfg(unix)]
#[test]
fn bound_return_is_held_while_a_queue_delivery_is_handed_but_unwritten() {
    let fx = fx("queue-handed");
    let t = agent_pane(&fx, "worker-1", P + 720);
    let _x = pane(&fx, "worker-2", P + 721);
    let w = CrLatch::install(&t, CrLatch { before_first_byte: true, ..Default::default() });
    assert_eq!(direct(&fx, Some(P + 721), &t, "M|x|AAA")["result"]["held"], json!("awaiting_submit"), "전제: 본문 보류");
    let e = fx.daemon.next_queue_entry("M|q|QQQ".into(), None, "test");
    t.pending_queue.lock().unwrap().push_back(e);
    assert!(
        crate::governance::deliver_head_locked(&fx.daemon, &t, true, false, None, None, None, None).is_some(),
        "전제: 큐 배달을 넘겼다"
    );
    assert!(t.inject_track.last_body().is_none(), "전제: 아직 한 바이트도 안 써졌다");
    restamp_handed(&t);
    let y = pair_return(&fx, Some(P + 721), &t);
    assert!(msg(&y).contains("[draft_gate:submit_settling]"), "넘긴 큐 글의 Return 바로 뒤에 본문을 세웠다: {y}");
    w.release();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut last = y;
    while last["result"]["sent"] != json!(true) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(settle_hint(&last).unwrap_or(25).clamp(5, 300)));
        last = pair_return(&fx, Some(P + 721), &t);
    }
    assert_eq!(last["result"]["sent"], json!(true), "배달이 끝나면 되돌려 둔 본문이 제 Return 으로 나간다: {last}");
    let o = wait_submit_consumed(&t);
    assert!(!o.inflight && o.pending == 0, "인계 표식이 남지 않는다: {o:?}");
}

/// 데몬이 만든 본문+Return 작업을 표식 없이 writer 에 넣는 자리가 다시 생기지 않게 — `Agent(` 로 넘기는 자리는 전부 `marked_submit_job` 을 지난다
/// (예외 하나 = 직접 경로 `hand_off_direct_job` · 제 정산이 같은 표식을 다룬다).
#[test]
fn daemon_made_submit_jobs_enter_the_writer_only_with_the_handed_mark() {
    let site = concat!("WriteReq::", "Agent(Box::new(");
    let mut got = Vec::new();
    for (f, src) in [
        ("boot_supervisor.rs", include_str!("boot_supervisor.rs")),
        ("channels.rs", include_str!("channels.rs")),
        ("governance.rs", include_str!("governance.rs")),
        ("handlers.rs", include_str!("handlers.rs")),
        ("schedule.rs", include_str!("schedule.rs")),
    ] {
        let marked = src.matches(&format!("{site}s.marked_submit_job(job))")).count() + src.matches(&format!("{site}surface.marked_submit_job(job))")).count();
        got.push((f, marked, src.matches(site).count() - marked));
    }
    assert_eq!(
        got,
        [("boot_supervisor.rs", 1, 0), ("channels.rs", 1, 0), ("governance.rs", 2, 0), ("handlers.rs", 0, 1), ("schedule.rs", 1, 0)],
        "(파일, 표식 있는 인계, 표식 없는 인계)"
    );
}

/// ★1.1.28(TICKET=cysr-flaky-1226) 데몬이 만든 글의 인계 표식은 **어떤 끝에서도** 내려간다 — 남으면 그 좌석의 다음 글이 되풀이해 보류된다.
/// ⑴ 받는 쪽이 거절(바이트 0) ⑵ 쓰는 도중 좌석이 죽음 — writer 가 끝나며 줄에 남은 작업까지 버려진다 ⑶ writer 가 이미 없음(인계 실패)
/// ⑷ 같은 요청이 두 번 들어옴(정산이 불리지 않을 수 있는 끝).
#[cfg(unix)]
#[test]
fn handed_mark_comes_down_on_every_end_of_a_daemon_made_job() {
    use crate::agent_write::{AgentJob, Plan, Request as WReq};
    let fx = fx("mark-ends");
    let job = |t: &Arc<Surface>, req: Arc<WReq>| AgentJob {
        attempt: None,
        request: req,
        plan: Plan::paste("M|d|DDD").with_submit(50, 0),
        proof: t.agent_proof(),
        journal: None,
        resume: None,
        settle: None,
        guard: None,
        note_body: true,
        body_owner: None,
    };
    let hand_off = |t: &Arc<Surface>, job: AgentJob| t.write_tx.try_send(crate::state::WriteReq::Agent(Box::new(t.marked_submit_job(job))));
    let new = |t: &Arc<Surface>, id: &str| WReq::new(id.into(), t.id, "test", crate::delivery::digest_text("M|d|DDD"));
    let down = |t: &Arc<Surface>, what: &str| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while t.inject_track.submit_pending_raw() != 0 {
            assert!(Instant::now() < deadline, "{what}: 인계 표식이 남았다({})", t.inject_track.submit_pending_raw());
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    struct Refuse;
    impl crate::agent_write::Proof for Refuse {
        fn admit(&self) -> Result<(), crate::receiver::ProofLoss> {
            Err(crate::receiver::ProofLoss::AgentDead)
        }
        fn recheck(&self, _: crate::agent_write::Phase) -> Result<(), crate::receiver::ProofLoss> {
            Ok(())
        }
    }
    let t = agent_pane(&fx, "worker-1", P + 740);
    *t.receiver_proof.lock().unwrap() = Some(Arc::new(Refuse));
    hand_off(&t, job(&t, new(&t, "refused"))).unwrap();
    down(&t, "⑴ 거절");

    // ⑷ 같은 요청을 두 번 — 둘째는 이미 끝난 요청이라 다시 돌거나 충돌로 끝난다. 어느 쪽이든 0.
    *t.receiver_proof.lock().unwrap() = None;
    let same = new(&t, "same");
    hand_off(&t, job(&t, same.clone())).unwrap();
    hand_off(&t, job(&t, same)).unwrap();
    down(&t, "⑷ 같은 요청 두 번");

    // ⑵ 첫 바이트 앞에 세워 두고 하나를 더 줄 세운 뒤 좌석을 죽인다.
    let w = CrLatch::install(&t, CrLatch { before_first_byte: true, ..Default::default() });
    for id in ["dead-1", "dead-2"] {
        hand_off(&t, job(&t, new(&t, id))).unwrap();
    }
    assert_eq!(t.inject_track.submit_pending_raw(), 2, "전제: 둘 다 넘겨진 채 서 있다");
    {
        let mut c = t.child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
    }
    w.release();
    down(&t, "⑵ 좌석이 죽음");

    // ⑶ 줄이 가득 차거나 writer 가 끝난 뒤 — 받아 주면 끝에서, 거절하면 그 자리에서 내려간다.
    let _ = hand_off(&t, job(&t, new(&t, "after-death")));
    down(&t, "⑶ 죽은 좌석에 넘김");
}

/// 정산 클로저가 **불리지 않고 버려져도** 표식이 내려간다(줄에 남은 채 writer 가 끝나는 길의 결정론 판).
#[cfg(unix)]
#[test]
fn handed_mark_comes_down_when_the_job_is_dropped_unrun() {
    let fx = fx("mark-drop");
    let t = agent_pane(&fx, "worker-1", P + 750);
    let job = t.marked_submit_job(crate::agent_write::AgentJob {
        attempt: None,
        request: crate::agent_write::Request::new("dropped".into(), t.id, "test", "sha".into()),
        plan: crate::agent_write::Plan::paste("M|d|DDD").with_submit(50, 0),
        proof: t.agent_proof(),
        journal: None,
        resume: None,
        settle: None,
        guard: None,
        note_body: true,
        body_owner: None,
    });
    assert_eq!(t.inject_track.submit_pending_raw(), 1, "넘기는 순간 오른다");
    drop(job);
    assert_eq!(t.inject_track.submit_pending_raw(), 0, "버려지면 내려간다");
}
