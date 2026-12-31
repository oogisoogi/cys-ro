//! ★1.1.25(TICKET=cysr-1125-gate-impl-1223 · DESIGN-v3) 승인 창 관문 — 데몬 RPC 회귀 핀.
//!
//! 좌석 = 진짜 PTY 에서 받은 바이트를 파일로 적기만 하는 `cat`(raw) · 화면 = 진짜 Claude 2.1.356 · codex 0.179.0 창을 파서에 그려 넣음.
//! 「창에 바이트 0」 은 계수가 아니라 **좌석이 실제로 받은 바이트**로 잰다: 끝 표식을 같은 writer 줄에 넣고 그 앞에 아무것도 없는지 본다.
//! 기존 RPC 만 쓴다(구현 전에도 컴파일되어 붉은 것을 실제로 볼 수 있게 · return_absorb_tests 와 같은 규약).
#![cfg(all(test, unix))]

use crate::handlers::{dispatch, Reply};
use crate::state::{Daemon, Surface, WriteReq};
use cys::Request;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, Instant};

const BASH: &str = include_str!("testdata/answer_gate/claude_bash.txt");
const ASK: &str = include_str!("testdata/answer_gate/claude_ask.txt");
const TRUST: &str = include_str!("testdata/answer_gate/claude_trust.txt");
/// 폴더 신뢰 창(2.1.280 · 첫기동 관문 목록이 이름으로 아는 옛 꼴). 2.1.356 의 새 질문 `Trust this folder?` = 위 TRUST.
const TRUST_KNOWN: &[u8] = include_bytes!("testdata/claude_2_1_280_folder_trust.raw");
const WRITE: &str = include_str!("testdata/answer_gate/claude_write.txt");
const PLAN: &str = include_str!("testdata/answer_gate/claude_plan.txt");
const MCP: &str = include_str!("testdata/answer_gate/claude_mcp.txt");
const CODEX_APPROVAL: &str = include_str!("testdata/answer_gate/codex_approval.txt");
const CODEX_RECAP: &str = include_str!("testdata/answer_gate/codex_recap.txt");
const CODEX_READY: &str = include_str!("testdata/answer_gate/codex_ready.txt");

const RULE: &str = "────────────────────────────────────────────────────────────";

/// 키 길 판독(`seat_approval_pending`)만 참인 화면 — 선택 표시가 아직 안 그려진 허락 창.
fn key_reader_only() -> String {
    BASH.replace("❯ 1. Yes", "  1. Yes")
}

/// 입력칸이 있는 평소 화면. 커서는 글 끝.
fn composer(text: &str) -> (String, (u16, u16)) {
    let col = 2 + text.chars().map(|c| if (c as u32) > 0x1100 { 2 } else { 1 }).sum::<u16>();
    (format!("⏺ 끝났습니다.\n\n{RULE}\n❯ {text}\n{RULE}\n  ? for shortcuts\n"), (4, col + 1))
}

struct Fx {
    daemon: Arc<Daemon>,
    dir: std::path::PathBuf,
    _g: MutexGuard<'static, ()>,
}

const KNOBS: [&str; 5] =
    ["CYS_ANSWER_GATE", "CYS_RETURN_ABSORB_SECS", "CYS_RETURN_ABSORB_REFLEX_MS", "CYS_MACHINE_INJECT_HOLD", "CYS_MACHINE_INJECT_HOLD_AXES"];

impl Drop for Fx {
    fn drop(&mut self) {
        for s in self.daemon.surfaces.lock().unwrap().values() {
            let mut child = s.child.lock().unwrap();
            let _ = child.kill();
            let _ = child.wait();
        }
        std::env::remove_var(cys::pack::ENV_PACK_DIR);
        KNOBS.iter().for_each(|k| std::env::remove_var(k));
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fx(tag: &str) -> Fx {
    let g = crate::governance::PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::delivery::tests::isolate_state_dir_for_thread(tag);
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!("cys-ag-{tag}-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("acl.json"), r#"{"default":"allow","rules":[]}"#).unwrap();
    std::env::set_var(cys::pack::ENV_PACK_DIR, &dir);
    KNOBS.iter().for_each(|k| std::env::remove_var(k));
    let daemon = Daemon::new(dir.join("cysd.sock"));
    crate::agent_write::set_test_sync_settle(true);
    Fx { daemon, dir, _g: g }
}

impl Fx {
    fn got_path(&self, s: &Surface) -> std::path::PathBuf {
        self.dir.join(format!("got-{}", s.id))
    }

    /// 살아 있는 에이전트 좌석 하나(받은 바이트를 파일로 적는다) + 그 좌석으로 풀리는 부른 쪽 pid.
    fn seat(&self, role: &str, agent: &str, pid: u32) -> Arc<Surface> {
        static K: AtomicU64 = AtomicU64::new(0);
        let tmp = self.dir.join(format!("new-{}", K.fetch_add(1, Ordering::Relaxed)));
        let cmd = format!("stty raw -echo; : > {0}; exec cat > {0}", tmp.display());
        let s = self.daemon.create_surface(None, Some(cmd), None, Some(role.into()), 44, 130).expect("create surface");
        crate::governance::test_wait_seat_runs(&s, "cat", &[]);
        std::fs::hard_link(&tmp, self.got_path(&s)).unwrap();
        self.daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
        *s.agent_meta.lock().unwrap() = Some((agent.into(), agent.into()));
        s.seat_cache.store(crate::governance::SeatState::Occupied.as_u8(), Ordering::Relaxed);
        self.daemon.caller_cache.lock().unwrap().insert(
            pid,
            crate::state::CallerCacheEntry::new(Some(s.id), crate::state::now_epoch(), None, self.daemon.caller_gen.load(Ordering::Relaxed)),
        );
        s
    }

    fn rpc(&self, pid: u32, method: &str, params: Value) -> Value {
        let req = Request { id: json!(7), method: method.into(), params };
        let Reply::Single(r) = dispatch(&self.daemon, req, Some(pid)) else { panic!("single reply") };
        r
    }

    fn key(&self, pid: u32, s: &Surface, key: &str) -> Value {
        self.rpc(pid, "surface.send_key", json!({"surface_id": s.id, "key": key, "queued": false, "pair_return": key == "Return"}))
    }

    /// `cys send-key --operator` 가 보내는 요청(답하기 표를 실음).
    fn answer(&self, pid: u32, s: &Surface, key: &str, token: &str) -> Value {
        self.rpc(pid, "surface.send_key", json!({"surface_id": s.id, "key": key, "queued": false, "pair_return": false, "answer_token": token}))
    }

    fn token(&self) -> String {
        self.daemon.operator_token.clone().expect("데몬 토큰")
    }

    fn text(&self, pid: u32, s: &Surface, text: &str, extra: Value) -> Value {
        let mut p = json!({"surface_id": s.id, "text": text, "quiet": true});
        for (k, v) in extra.as_object().into_iter().flatten() {
            p[k] = v.clone();
        }
        self.rpc(pid, "surface.send_text", p)
    }

    /// 지금까지 좌석이 받은 바이트(이 호출이 넣은 끝 표식은 뺀다). 부를 때마다 앞의 것은 비운다.
    fn bytes(&self, s: &Surface) -> Vec<u8> {
        static N: AtomicU64 = AtomicU64::new(0);
        let mark = format!("<<END{}>>", N.fetch_add(1, Ordering::Relaxed));
        s.write_tx.send(WriteReq::Data(mark.clone().into_bytes())).unwrap();
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let all = std::fs::read(self.got_path(s)).unwrap();
            if let Some(i) = all.windows(mark.len()).position(|w| w == mark.as_bytes()) {
                let from = all[..i].windows(5).rposition(|w| w == b"<<END").map_or(0, |b| {
                    b + all[b..i].windows(2).position(|w| w == b">>").expect("앞 표식의 끝") + 2
                });
                return all[from..i].to_vec();
            }
            assert!(Instant::now() < end, "좌석이 끝 표식을 못 받았다");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn events(&self, name: &str) -> Vec<Value> {
        self.daemon.bus.tail(2000).into_iter().filter(|e| e["name"] == name).collect()
    }
}

fn paint_at(s: &Surface, screen: &str, cursor: Option<(u16, u16)>) {
    let mut p = s.parser.lock().unwrap();
    p.process(b"\x1b[2J\x1b[H");
    p.process(screen.trim_end_matches('\n').replace('\n', "\r\n").as_bytes());
    if let Some((r, c)) = cursor {
        p.process(format!("\x1b[{r};{c}H").as_bytes());
    }
}

fn paint(s: &Surface, screen: &str) {
    paint_at(s, screen, None);
}

fn show_composer(s: &Surface, text: &str) {
    let (scr, cur) = composer(text);
    paint_at(s, &scr, Some(cur));
}

fn queue(s: &Surface) -> Vec<String> {
    s.pending_queue.lock().unwrap().iter().map(|e| e.text.clone()).collect()
}

fn refused(r: &Value, what: &str) {
    assert_eq!(r["ok"], json!(false), "{what}: 거절해야 한다: {r}");
    assert_eq!(r["error"]["code"], json!(cys::ERR_APPROVAL_SCREEN), "{what}: 코드: {r}");
}

/// 거절 + 창에 닿은 바이트 0 + 큐 0.
fn refused_clean(fx: &Fx, s: &Surface, r: &Value, what: &str) {
    refused(r, what);
    assert_eq!(fx.bytes(s), b"", "{what}: 창에 바이트가 닿았다");
    assert!(queue(s).is_empty(), "{what}: 큐에 들어갔다: {:?}", queue(s));
}

const M: u32 = 997_100;
const C: u32 = 997_101;
const W: u32 = 997_102;
const T: u32 = 997_103;
/// 좌석 밖 — launchd(진짜 프로세스 · 이 데몬 좌석의 자손이 아님).
const OUT: u32 = 1;

struct Cast {
    #[allow(dead_code)]
    master: Arc<Surface>,
    #[allow(dead_code)]
    cso: Arc<Surface>,
    #[allow(dead_code)]
    worker: Arc<Surface>,
}

fn cast(fx: &Fx) -> Cast {
    let c = Cast { master: fx.seat("master", "claude", M), cso: fx.seat("cso", "claude", C), worker: fx.seat("worker-9", "claude", W) };
    assert_eq!(crate::caller_session::classify_unresolved(&fx.daemon, OUT), crate::caller_session::CallerClass::Outside, "전제: pid 1 = 좌석 밖");
    c
}

fn dialogs() -> Vec<(&'static str, &'static str, String)> {
    vec![
        ("Bash 허락 창", "claude", BASH.into()),
        ("질문 창", "claude", ASK.into()),
        ("신뢰 창", "claude", TRUST.into()),
        ("codex 허락 창", "codex", CODEX_APPROVAL.into()),
        ("codex 권유 창", "codex", CODEX_RECAP.into()),
        ("키 길 판독만 참", "claude", key_reader_only()),
    ]
}

// ───────────────────────────── R1 ─────────────────────────────

/// 표식 없는 맨 키는 누가 보내도(워커·좌석 밖·master·cso) 창에 닿지 않는다 · 답이 바로 칠 명령을 준다.
#[test]
fn r1_bare_keys_never_reach_a_dialog_whoever_sends_them() {
    let fx = fx("r1");
    let _c = cast(&fx);
    let mut bad = Vec::new();
    for (name, agent, screen) in dialogs() {
        let t = fx.seat("worker-1", agent, T);
        paint(&t, &screen);
        for (who, pid) in [("워커", W), ("좌석 밖", OUT), ("master", M), ("cso", C)] {
            for key in ["Return", "1", "Down", "Escape", "C-u", "C-c"] {
                let r = fx.key(pid, &t, key);
                let got = fx.bytes(&t);
                if r["error"]["code"] != json!(cys::ERR_APPROVAL_SCREEN) || !got.is_empty() || !queue(&t).is_empty() {
                    bad.push(format!("{name} · {who} · {key}: 바이트 {got:?} · 큐 {} · {}", queue(&t).len(), r["error"]["code"]));
                }
            }
            let r = fx.rpc(pid, "surface.send_key", json!({"surface_id": t.id, "key": "Return", "queued": true}));
            if r["error"]["code"] != json!(cys::ERR_APPROVAL_SCREEN) || !queue(&t).is_empty() {
                bad.push(format!("{name} · {who} · --queued Return: 큐 {} · {r}", queue(&t).len()));
            }
            t.pending_queue.lock().unwrap().clear();
        }
        let msg = fx.key(M, &t, "Down")["error"]["message"].as_str().unwrap_or("").to_string();
        let cmd = format!("cys --socket {} send-key --operator --surface surface:{} Down", fx.daemon.socket_path.display(), t.id); // 기본 소켓이 아닌 데몬(S1)
        if !msg.contains(&cmd) || msg.contains(cys::MSG_TYPING_GUARD) {
            bad.push(format!("{name}: 거절 글에 바로 칠 명령이 없다: {msg}"));
        }
        let wmsg = fx.key(W, &t, "Return")["error"]["message"].as_str().unwrap_or("").to_string();
        if wmsg.contains("--operator") || !wmsg.contains("master") {
            bad.push(format!("{name}: 워커에게 답하는 명령을 줬거나 master 에게 알리라는 말이 없다: {wmsg}"));
        }
    }
    assert!(bad.is_empty(), "{} 건\n{}", bad.len(), bad.join("\n"));
}

/// 나머지 진짜 창(쓰기·계획·MCP)도 맨 Return 이 닿지 않는다.
#[test]
fn r1_other_real_claude_dialogs_are_seen() {
    let fx = fx("r1b");
    let _c = cast(&fx);
    let t = fx.seat("worker-1", "claude", T);
    for (name, scr) in [("쓰기", WRITE), ("계획", PLAN), ("MCP", MCP)] {
        paint(&t, scr);
        let r = fx.key(M, &t, "Return");
        refused_clean(&fx, &t, &r, name);
    }
}

// ───────────────────────────── R2 · R16 ─────────────────────────────

/// 좌석 밖에서 글 바로 뒤의 Return 이 창을 누르지 않는다 · 글은 큐에 1건.
#[test]
fn r2_the_return_after_an_outside_send_does_not_answer_the_dialog() {
    for (name, agent, screen) in dialogs() {
        let fx = fx("r2");
        let _c = cast(&fx);
        let t = fx.seat("worker-1", agent, T);
        paint(&t, &screen);
        let first = fx.text(OUT, &t, "보고 하나", json!({}));
        // 지금처럼 = 타이핑 가드 문구로 거절 → 명령줄 도구가 --queued 로 한 번 넘긴다.
        let msg = first["error"]["message"].as_str().unwrap_or("").to_string();
        assert!(msg.contains(cys::MSG_TYPING_GUARD) && msg.contains("[draft_gate:modal]"), "{name}: {first}");
        let q = fx.text(OUT, &t, "보고 하나", json!({"queued": true, "absorb_return": true}));
        assert_eq!(q["ok"], json!(true), "{name}: {q}");
        let r = fx.key(OUT, &t, "Return");
        refused(&r, name);
        assert_eq!(fx.bytes(&t), b"", "{name}: 창에 바이트가 닿았다");
        assert_eq!(queue(&t), ["보고 하나"], "{name}");
    }
}

/// master 좌석의 글이 큐로 간 뒤 늦게 온 Return 도 창을 못 누른다.
#[test]
fn r16_a_late_pair_return_from_master_does_not_answer_the_dialog() {
    let fx = fx("r16");
    let _c = cast(&fx);
    std::env::set_var("CYS_RETURN_ABSORB_REFLEX_MS", "40");
    let t = fx.seat("worker-1", "claude", T);
    paint(&t, ASK);
    let q = fx.text(M, &t, "지시 하나", json!({"queued": true, "absorb_return": true}));
    assert_eq!(q["result"]["return_absorb"], json!(true), "{q}");
    std::thread::sleep(Duration::from_millis(120));
    let r = fx.key(M, &t, "Return");
    refused(&r, "늦은 짝 Return");
    assert_eq!(fx.bytes(&t), b"");
    assert_eq!(queue(&t), ["지시 하나"]);
}

// ───────────────────────────── R3 · R11 ─────────────────────────────

/// Ctrl-U 를 앞세운 글 · 제출·취소 바이트가 섞인 글 · 좌석이 흉내 낸 사람 입력은 Ctrl-U 까지 바이트 0.
#[test]
fn r3_text_that_carries_keys_is_refused_before_any_byte() {
    let fx = fx("r3");
    let _c = cast(&fx);
    for (name, agent, screen) in dialogs() {
        let t = fx.seat("worker-1", agent, T);
        paint(&t, &screen);
        for (what, pid, text, extra) in [
            ("--clear-first(master)", M, "/clear", json!({"clear_first": true})),
            ("--clear-first(좌석 밖)", OUT, "지시", json!({"clear_first": true})),
            ("1 뒤 Ctrl-U", OUT, "1\u{15}", json!({})),
            ("1 뒤 CR", M, "1\r", json!({})),
            ("Ctrl-C", W, "\u{3}", json!({})),
            ("좌석의 human:true", W, "2\u{15}", json!({"human": true})),
            ("좌석의 human:true · 숫자만", W, "2", json!({"human": true})),
            ("권위 --clear-first", M, "/clear", json!({"clear_first": true, "authoritative": true})),
        ] {
            let r = fx.text(pid, &t, text, extra.clone());
            let got = fx.bytes(&t);
            assert_eq!(got, b"", "{name} · {what}: 창에 바이트가 닿았다 · {r}");
            assert!(queue(&t).is_empty(), "{name} · {what}: 큐에 들어갔다");
            assert_eq!(r["ok"], json!(false), "{name} · {what}: {r}");
            // 사람 글자 하나는 보통 글(큐 전환)로, 나머지는 거절로 답한다.
            if text != "2" {
                refused(&r, &format!("{name} · {what}"));
            }
        }
        assert!(t.last_human_input.lock().unwrap().is_none(), "{name}: 거절된 흉내가 사람 자판으로 남았다");
    }
}

/// (master#a26d62b8 2) 줄바꿈만 있는 여러 줄 글은 보통 글 → 큐로 · CRLF(윈도우)도 같다 · CR 하나가 섞이면 거절.
#[test]
fn r3_multi_line_reports_still_go_to_the_queue_even_with_crlf() {
    let fx = fx("r3lf");
    let _c = cast(&fx);
    let t = fx.seat("worker-1", "claude", T);
    paint(&t, BASH);
    for body in ["첫 줄\n둘째 줄\n", "첫 줄\r\n둘째 줄\r\n"] {
        let r = fx.text(W, &t, body, json!({}));
        let msg = r["error"]["message"].as_str().unwrap_or("");
        assert!(msg.contains(cys::MSG_TYPING_GUARD) && msg.contains("[draft_gate:modal]"), "큐로 넘길 답이 아니다: {r}");
        let q = fx.text(W, &t, body, json!({"queued": true}));
        assert_eq!(q["ok"], json!(true), "{q}");
        assert_eq!(fx.bytes(&t), b"");
    }
    assert_eq!(queue(&t).len(), 2);
    let r = fx.text(W, &t, "첫 줄\r둘째 줄", json!({}));
    refused(&r, "CR 이 섞인 글");
    assert_eq!(fx.bytes(&t), b"");
    assert_eq!(queue(&t).len(), 2);
}

/// 앱 대화 화면의 말(`chat_send` 요청 꼴)은 창에 바이트 0 · 앱이 다시 붙잡는 코드(`approval_screen`).
#[test]
fn r11_a_chat_line_is_held_by_the_app_when_a_dialog_is_up() {
    let fx = fx("r11");
    let _c = cast(&fx);
    for (name, agent, screen) in dialogs() {
        let t = fx.seat("worker-1", agent, T);
        let tok = fx.token();
        let chat = || {
            fx.text(OUT, &t, "안녕", json!({"human": true, "clear_first": true, "refuse_on_approval": true,
                                            "operator_token": tok, "owner_token": tok}))
        };
        paint(&t, &screen);
        let r = chat();
        refused_clean(&fx, &t, &r, name);
        assert!(t.last_human_input.lock().unwrap().is_none(), "{name}: 거절된 말이 사람 자판으로 남았다");
        paint(&t, if agent == "codex" { CODEX_READY } else { "" });
        if agent == "claude" {
            show_composer(&t, "");
        }
        assert_eq!(chat()["ok"], json!(true), "{name}: 창이 닫히면 다시 보낸 말이 들어간다");
        let got = fx.bytes(&t);
        assert_eq!(String::from_utf8_lossy(&got).matches("안녕").count(), 1, "{name}: {got:?}");
    }
}

// ───────────────────────────── R4 ─────────────────────────────

/// 데몬이 스스로 넣는 글 — 옛 스위치(축·생산자)를 꺼도 창 위에는 쓰지 않는다(예약 글의 큐 전환은 schedule.rs 시험).
#[test]
fn r4_machine_writes_see_the_dialog_even_with_the_old_axes_off() {
    use crate::governance::{machine_direct_hold, MachineHold, MachineHoldAxes};
    let fx = fx("r4");
    for (name, agent, screen) in dialogs() {
        let t = fx.seat("worker-1", agent, T);
        paint(&t, &screen);
        std::env::remove_var("CYS_MACHINE_INJECT_HOLD_AXES");
        let on = MachineHoldAxes { modal: true, ..MachineHoldAxes::NONE };
        assert_eq!(machine_direct_hold(&fx.daemon, &t, on), Some(MachineHold::Modal), "{name}");
        std::env::set_var("CYS_MACHINE_INJECT_HOLD_AXES", "0");
        assert_eq!(machine_direct_hold(&fx.daemon, &t, on), Some(MachineHold::Modal), "{name} · 옛 축 끔");
    }
}

/// (처분 10 · agy 1) 빈 좌석(`ShellOnly`)에는 창이 있을 수 없다(두 판정이 같은 값을 반대로 요구) · 관측 패닉(`ProbeFailed`)은 창 판독도 같은 자물쇠에서 죽어
/// 창을 볼 수 없다. 고칠 것 하나 = 옛 축을 끈 채 창 판독이 패닉하면 생산자 스레드로 새지 않고 `ProbeFailed` 로 접힌다.
#[test]
fn r4_a_panicking_dialog_reader_is_folded_not_leaked() {
    use crate::governance::{machine_direct_hold, MachineHold, MachineHoldAxes, SeatState};
    let fx = fx("r4panic");
    let t = fx.seat("worker-1", "claude", T);
    paint(&t, BASH);
    let was = t.seat_cache.swap(SeatState::Empty as u8, Ordering::Relaxed);
    assert_eq!(machine_direct_hold(&fx.daemon, &t, MachineHoldAxes { shell: true, ..MachineHoldAxes::NONE }), Some(MachineHold::ShellOnly));
    assert!(!crate::answer_gate::dialog_on(&fx.daemon, &t), "빈 좌석의 옛 화면은 창이 아니다");
    t.seat_cache.store(was, Ordering::Relaxed);
    let t2 = t.clone();
    let _ = std::thread::spawn(move || {
        let _g = t2.agent_meta.lock().unwrap();
        panic!("검체: agent_meta 독살");
    })
    .join();
    let on = MachineHoldAxes { modal: true, ..MachineHoldAxes::NONE };
    for axes in [None, Some("0")] {
        match axes {
            Some(v) => std::env::set_var("CYS_MACHINE_INJECT_HOLD_AXES", v),
            None => std::env::remove_var("CYS_MACHINE_INJECT_HOLD_AXES"),
        }
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| machine_direct_hold(&fx.daemon, &t, on)));
        assert_eq!(r.ok(), Some(Some(MachineHold::ProbeFailed)), "옛 축 {axes:?}: 패닉이 부른 쪽으로 샜다");
    }
    t.agent_meta.clear_poison();
}

// ───────────────────────────── R5 ─────────────────────────────

/// 자격 있는 `--operator` 키는 짝 맞출 글·삼키기 표가 남아 있어도 창에 닿는다 · 글은 그대로 남는다.
#[test]
fn r5_operator_keys_reach_the_dialog_past_held_bodies_and_absorb_tickets() {
    let fx = fx("r5");
    let _c = cast(&fx);
    let tok = fx.token();
    for (who, pid, token) in [("master", M, ""), ("cso", C, ""), ("좌석 밖 + 표", OUT, tok.as_str())] {
        let t = fx.seat("worker-1", "claude", T);
        show_composer(&t, "");
        // launchd(pid 1)는 시작 시각을 못 읽어 글을 보류할 수 없다 → 좌석 밖 줄의 보류 글은 master 가 남긴다.
        let h = fx.text(if pid == OUT { M } else { pid }, &t, "보류된 글", json!({}));
        assert_eq!(h["result"]["held"], json!("awaiting_submit"), "{who}: 전제: {h}");
        paint(&t, BASH);
        fx.text(pid, &t, "큐로 간 글", json!({"queued": true, "absorb_return": true}));
        for (key, want) in [("Down", &b"\x1b[B"[..]), ("Return", b"\r"), ("2", b"2"), ("Escape", b"\x1b")] {
            let r = fx.answer(pid, &t, key, token);
            assert_eq!(r["ok"], json!(true), "{who} · {key}: {r}");
            assert_eq!(fx.bytes(&t), want, "{who} · {key}");
        }
        assert_eq!(t.submit_assoc.lock().unwrap().len(), 1, "{who}: 보류한 글을 꺼냈다");
        assert_eq!(queue(&t), ["큐로 간 글"], "{who}");
        assert_eq!(fx.events("approval_gate.answered").iter().filter(|e| e["payload"]["surface_ref"] == json!(cys::surface_ref(t.id))).count(), 4, "{who}: 누가 답했나 기록");
    }
}

/// 자격 없는 쪽의 `--operator` = 거절 · 자기 좌석의 창 = 거절 · 틀린 표 = 거절.
#[test]
fn r5_operator_flag_does_not_open_the_gate_for_ineligible_callers() {
    let fx = fx("r5no");
    let c = cast(&fx);
    let tok = fx.token();
    let _rv = fx.seat("reviewer-codex", "codex", W + 50);
    let t = fx.seat("worker-1", "claude", T);
    paint(&t, BASH);
    for (who, pid, token) in [("워커", W, tok.as_str()), ("리뷰어", W + 50, &tok), ("좌석 밖 · 표 없음", OUT, ""), ("좌석 밖 · 틀린 표", OUT, "x")] {
        let r = fx.answer(pid, &t, "Return", token);
        refused_clean(&fx, &t, &r, who);
    }
    paint(&c.master, BASH);
    let r = fx.answer(M, &c.master, "Return", &tok);
    refused_clean(&fx, &c.master, &r, "master 자기 좌석의 창");
}

/// TICKET=cysr1130-rust-1230 — 뒤의 동작까지 허락하는 창: 마스터의 `--operator` 는 허락이 될 수 있는 키를 못 넣는다(전에는 카드만 막고 이 길은 열려 있었다).
/// 거부하는 키 · 한 번만 허락하는 같은 꼴의 창 · 바깥 셸의 사람 · 앱에서 누른 사람의 키는 전처럼 들어간다.
#[test]
fn r5_operator_cannot_grant_a_window_that_also_allows_later_actions() {
    const ONCE: &str = include_str!("testdata/claude_2_1_357_auto_check_then_permission_120x40.txt");
    let standing = ONCE.replace(
        "Auto mode can't check actions in this session, so this one needs your approval",
        "An earlier request got no answer, so this one needs your approval. If you allow it, later actions won't\n need your approval for this reason.",
    );
    assert_ne!(standing, ONCE);
    let on_yes = |w: &str| w.replace(" ❯ No\n   Yes\n", "   No\n ❯ Yes\n");
    let numbered = |w: &str| w.replace(" ❯ No\n   Yes\n", " ❯ 1. Yes\n   2. No, and tell Claude what to do differently\n");
    let show = |s: &Surface, w: &str| {
        let row = w.lines().collect::<Vec<_>>().iter().rposition(|l| l.trim_start().starts_with('❯')).expect("고른 줄") + 1;
        paint_at(s, w, Some((row as u16, 2)));
    };
    // 명령 글에 「2. No」 가 섞이고 진짜 둘째 선택지는 번호가 안 읽히는 창 — 번호 2 는 거부가 아니다(앞 판은 「2. No」 하나만 보고 통과시켰다).
    let quoted = |w: &str| {
        w.replace("\n Do you want to proceed?", "\n 2. No\n\n Do you want to proceed?").replace(" ❯ No\n   Yes\n", " ❯ 1. Yes\n   Yes, always\n")
    };
    let three = |w: &str| w.replace(" ❯ No\n   Yes\n", " ❯ 1. Yes\n   2. Yes, always\n   3. No\n");
    let fx = fx("r5standing");
    let _c = cast(&fx);
    let tok = fx.token();
    let t = fx.seat("worker-1", "claude", T);
    let passed = [
        ("거부 · Esc", M, standing.clone(), "Escape", &b"\x1b"[..]),
        ("거부 · No 를 고른 Return", M, standing.clone(), "Return", b"\r"),
        ("거부 · No 의 번호", M, numbered(&standing), "2", b"2"),
        ("거부 · 선택지가 셋인 창의 No 번호", M, three(&standing), "3", b"3"),
        ("한 번만 허락하는 창", M, on_yes(ONCE), "Return", b"\r"),
        ("한 번만 허락하는 창 · 번호", M, numbered(ONCE), "1", b"1"),
        ("바깥 셸의 사람", OUT, on_yes(&standing), "Return", b"\r"),
    ];
    for (what, pid, window, key, want) in &passed {
        show(&t, window);
        let r = fx.answer(*pid, &t, key, &tok);
        assert_eq!(r["ok"], json!(true), "{what}: {r}");
        assert_eq!(fx.bytes(&t), *want, "{what}");
    }
    for (what, pid, window, key) in [
        ("master · Yes 를 고른 Return", M, on_yes(&standing), "Return"),
        ("cso · Yes 를 고른 Return", C, on_yes(&standing), "Return"),
        ("별칭 C-m", M, on_yes(&standing), "C-m"),
        ("번호 1", M, numbered(&standing), "1"),
        ("명령 글에 섞인 2. No", M, quoted(&standing), "2"),
        ("셋 가운데 둘째", M, three(&standing), "2"),
        ("선택 옮기기", M, standing.clone(), "Down"),
        ("뜻을 모르는 키", M, standing.clone(), "Tab"),
    ] {
        show(&t, &window);
        let r = fx.answer(pid, &t, key, &tok);
        refused_clean(&fx, &t, &r, what);
        let msg = r["error"]["message"].as_str().unwrap_or("").to_string();
        assert!(msg.contains("대신 허락하지 말고") && !msg.contains("--operator"), "{what}: {msg}");
    }
    let whys: Vec<Value> = fx.events("approval_gate.refused").iter().map(|e| e["payload"]["reason"].clone()).collect();
    assert_eq!(whys, vec![json!("standing_allow"); 8]);
    // 사용자가 앱에서 누른 키.
    show(&t, &on_yes(&standing));
    let r = fx.text(OUT, &t, "\r", json!({"human": true}));
    assert_eq!(r["ok"], json!(true), "사람의 키를 막았다: {r}");
    assert_eq!(fx.bytes(&t), b"\r");
}

/// 사람이 방금 자판을 썼으면 `--operator` 도 거절 · 큐로 가지 않는다.
#[test]
fn r5_operator_yields_to_a_human_who_just_typed_without_queueing() {
    let fx = fx("r5hum");
    let _c = cast(&fx);
    let t = fx.seat("worker-1", "claude", T);
    paint(&t, BASH);
    *t.last_human_input.lock().unwrap() = Some(Instant::now());
    let r = fx.answer(M, &t, "Return", "");
    assert_eq!(r["error"]["code"], json!(cys::ERR_TYPING_GUARD), "{r}");
    assert_eq!(fx.bytes(&t), b"");
    assert!(queue(&t).is_empty());
}

/// 답하기 표는 송신 ACL 을 열지 않는다(리뷰어 → 워커 금지 그대로).
#[test]
fn r5_answer_token_does_not_open_the_send_acl() {
    let fx = fx("r5acl");
    let _rv = fx.seat("reviewer-codex", "codex", W + 60);
    let t = fx.seat("worker-1", "claude", T);
    std::fs::write(fx.dir.join("acl.json"), r#"{"default":"allow","rules":[{"from":"reviewer*","to":"worker*","allow":false}]}"#).unwrap();
    paint(&t, BASH);
    let r = fx.answer(W + 60, &t, "Return", &fx.token());
    assert_eq!(r["error"]["code"], json!("acl_denied"), "{r}");
    assert_eq!(fx.bytes(&t), b"");
}

// ───────────────────────────── R6 · R7 · R8 · R10 ─────────────────────────────

/// 스위치 0 = 1.1.24 그대로: 맨 Return 이 창에 닿는다(환경값 · 정책 파일).
#[test]
fn r6_the_switch_off_restores_the_old_behaviour() {
    let fx = fx("r6off");
    let _c = cast(&fx);
    let t = fx.seat("worker-1", "claude", T);
    paint(&t, BASH);
    std::env::set_var("CYS_ANSWER_GATE", "0");
    let r = fx.key(M, &t, "Return");
    assert_eq!(r, json!({"id": 7, "ok": true, "result": {"surface_id": t.id, "key": "Return", "sent": true}}), "답이 1.1.24 와 다르다");
    assert_eq!(fx.bytes(&t), b"\r");
    assert!(fx.events("approval_gate.refused").is_empty() && fx.events("approval_gate.answered").is_empty());
}

/// 창이 안 보이는 화면 = 종전 그대로(평소·초안·codex 대기·답 본문에 창을 인용한 화면).
#[test]
fn r6_screens_without_a_dialog_are_untouched() {
    let fx = fx("r6idle");
    let _c = cast(&fx);
    let quote = format!("⏺ 이렇게 떴습니다:\n   Do you want to proceed?\n   ❯ 1. Yes\n     2. No\n   esc to cancel\n\n{RULE}\n❯ \n{RULE}\n  ? for shortcuts\n");
    for (name, agent, scr, cur) in [
        ("평소", "claude", composer("").0, Some(composer("").1)),
        ("답 본문에 창 인용", "claude", quote, Some((8, 3))),
        ("codex 대기", "codex", CODEX_READY.to_string(), Some((37, 3))),
        ("codex 답 본문에 권유 문구 인용", "codex", CODEX_READY.replace("• I’ll run that exact command.", "• 창 아래에 enter select · esc dismiss 라고 적혀 있습니다."), Some((37, 3))),
        ("일하는 중", "claude", format!("✻ Working… (3s · esc to interrupt)\n\n{RULE}\n❯ \n{RULE}\n"), Some((4, 3))),
    ] {
        let t = fx.seat("worker-1", agent, T);
        paint_at(&t, &scr, cur);
        for (key, want) in [("Down", &b"\x1b[B"[..]), ("Return", b"\r"), ("C-u", b"\x15")] {
            let r = fx.key(W, &t, key);
            assert_eq!(r["ok"], json!(true), "{name} · {key}: {r}");
            assert_eq!(fx.bytes(&t), want, "{name} · {key}");
        }
        assert!(fx.events("approval_gate.refused").is_empty(), "{name}");
    }
}

/// 대화 본문이 창의 안내 줄(claude 2.1.356 · codex 허락 창)을 말할 뿐인 보통 화면 = 창이 아니다(빈 입력칸 · 쓰다 만 글이 있는 입력칸 · 일하는 중 · codex).
#[test]
fn r6_a_chat_body_that_mentions_the_footer_is_not_a_dialog() {
    let fx = fx("r6foot");
    let _c = cast(&fx);
    let mut bad = Vec::new();
    for foot in [
        "enter to confirm · esc to cancel",
        "enter to select · ↑/↓ to navigate · esc to cancel",
        // ★틈 4(REPORT §4-4 · master#2ae1010d) 옛 대문자 안내 줄 — 지금 붉음: 글이 있는 입력칸 · codex 대기.
        "Enter to confirm · Esc to cancel",
        "Enter to select · ↑/↓ to navigate · Esc to cancel",
    ] {
        let say = format!("⏺ 창 맨 아래에는 이렇게 적혀 있습니다.\n  {foot}");
        let ko = |draft: &str| {
            let (scr, (r, c)) = composer(draft);
            (scr.replace("⏺ 끝났습니다.", &say), Some((r + 1, c)))
        };
        for (name, agent, (scr, cur)) in [
            ("빈 입력칸", "claude", ko("")),
            ("쓰다 만 글이 있는 입력칸", "claude", ko("다음 작업")),
            ("일하는 중", "claude", (format!("{say}\n\n✻ Working… (3s · esc to interrupt)\n\n{RULE}\n❯ \n{RULE}\n"), Some((7, 3)))),
            ("codex 대기", "codex", (CODEX_READY.replace("• I’ll run that exact command.", &format!("• 창 아래에 {foot} 이라고 적혀 있습니다.")), Some((37, 3)))),
        ] {
            assert!(scr.contains(foot), "{name}: 전제");
            let t = fx.seat("worker-1", agent, T);
            paint_at(&t, &scr, cur);
            let r = fx.key(W, &t, "Down");
            let got = fx.bytes(&t);
            if r["ok"] != json!(true) || got != b"\x1b[B" {
                bad.push(format!("{foot} · {name}: 바이트 {got:?} · {}", r["error"]["code"]));
            }
        }
    }
    // (처분 3 · codex r1 4) codex 권유 창의 안내 줄을 답 끝에서 설명한 화면 — 위쪽 `›` 는 사용자의 옛 질문이다.
    for body in [
        "› 창 안내 줄이 뭐예요?\n\n• 맨 아래에는 이렇게 적혀 있습니다.\n\n  ↑↓ choose · enter select · esc dismiss",
        "› 창 안내 줄이 뭐예요?\n\n• 맨 아래에는 이렇게 적혀 있습니다.\n  ↑↓ choose · enter select · esc dismiss",
    ] {
        let t = fx.seat("worker-1", "codex", T);
        let scr = format!("{body}\n\n{RULE}\n› Ask Codex to do anything\n{RULE}\n  GPT-6.1-Sol high · ~/w\n");
        let row = scr.lines().position(|l| l.starts_with("› Ask")).unwrap() as u16 + 1;
        paint_at(&t, &scr, Some((row, 3)));
        let r = fx.key(W, &t, "Down");
        if r["ok"] != json!(true) || fx.bytes(&t) != b"\x1b[B" {
            bad.push(format!("권유 줄 인용: {}", r["error"]["code"]));
        }
    }
    assert!(bad.is_empty(), "보통 화면을 창으로 읽었다 {} 건\n{}", bad.len(), bad.join("\n"));
}

/// 틈 4 의 반대쪽 — 대문자 안내 줄이 **맨 아래**에 있는 진짜 창(옛 판 Claude)은 고친 뒤에도 창이다(초록 유지).
#[test]
fn r6_an_old_dialog_with_the_uppercase_footer_at_the_bottom_is_still_a_dialog() {
    let fx = fx("r6upper");
    let _c = cast(&fx);
    let t = fx.seat("worker-1", "claude", T);
    for foot in ["Enter to confirm · Esc to cancel", "Enter to select · ↑/↓ to navigate · Esc to cancel"] {
        paint(&t, &format!("⏺ 작업\n{RULE}\n Which one?\n\n ❯ 1. First\n   2. Second\n\n {foot}\n"));
        let r = fx.key(M, &t, "Return");
        refused_clean(&fx, &t, &r, foot);
    }
}

/// 죽은 좌석(창 그림 아래 셸)과 살았는지 모르는 좌석은 막지 않는다 — 되살리기의 입력줄 정리 키가 닿는다.
#[test]
fn r7_r8_dead_or_unknown_seats_are_not_gated() {
    use crate::governance::SeatState;
    let fx = fx("r7");
    let _c = cast(&fx);
    for (name, state, exit_notified) in
        [("맨 셸", SeatState::Empty, false), ("종료 관측", SeatState::Occupied, true), ("모름", SeatState::Unknown, false)]
    {
        let t = fx.seat("worker-1", "claude", T);
        paint(&t, BASH);
        t.seat_cache.store(state.as_u8(), Ordering::Relaxed);
        t.agent_exit_notified.store(exit_notified, Ordering::Relaxed);
        let r = fx.key(OUT, &t, "C-u");
        assert_eq!(r["ok"], json!(true), "{name}: {r}");
        assert_eq!(fx.bytes(&t), b"\x15", "{name}");
    }
}

/// 좌석 표가 아직 「차 있음」 인데 실제로는 셸만 남은 좌석(감시 주기 사이) — 거절하기 직전에 다시 재서 막지 않는다.
#[test]
fn r7_a_seat_whose_agent_just_died_is_measured_again_before_refusing() {
    let fx = fx("r7stale");
    let _c = cast(&fx);
    // exec: 로그인 셸이 bash 면(원격 맥 러너) 명령 앞의 `export PATH=…;` 탓에 마지막 명령이 자식으로 떠 좌석이 끝까지 「차 있음」 이다.
    let s = fx.daemon.create_surface(None, Some("exec /bin/bash --norc --noprofile".into()), None, Some("worker-1".into()), 44, 130).unwrap();
    fx.daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
    *s.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
    let end = Instant::now() + Duration::from_secs(10);
    while !crate::governance::agent_seat_vacant_now(&s) {
        assert!(Instant::now() < end, "전제: 맨 셸 좌석");
        std::thread::sleep(Duration::from_millis(50));
    }
    s.seat_cache.store(crate::governance::SeatState::Occupied.as_u8(), Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(300)); // bash 프롬프트 출력이 그림을 덮지 않게
    paint(&s, BASH);
    let r = fx.key(OUT, &s, "C-u");
    assert_eq!(r["ok"], json!(true), "{r}");
}

/// 앱 자판(운영자 표 · 표 없는 옛 앱)은 창에 닿는다.
#[test]
fn r10_app_keystrokes_reach_the_dialog() {
    let fx = fx("r10");
    let t = fx.seat("worker-1", "claude", T);
    let tok = fx.token();
    for (name, scr) in [("허락", BASH), ("질문", ASK)] {
        paint(&t, scr);
        for extra in [json!({"human": true, "operator_token": tok, "owner_token": tok}), json!({"human": true})] {
            for text in ["\r", "2", "\u{1b}[B", "\u{15}"] {
                let r = fx.text(OUT, &t, text, extra.clone());
                assert_eq!(r["ok"], json!(true), "{name} · {text:?}: {r}");
                assert_eq!(fx.bytes(&t), text.as_bytes(), "{name}");
            }
        }
    }
}

// ───────────────────────────── R17(데몬 쪽) ─────────────────────────────

/// 창이 열린 좌석에 권위 주입(기동)이 온다 → 큐로 넘길 답 · 바이트 0(종전 = 권위라 판정을 건너뛰고 Return 때 창에 썼다).
#[test]
fn r17_an_authoritative_boot_body_is_turned_to_the_queue_not_written() {
    for (name, agent, screen) in dialogs() {
        let fx = fx("r17");
        let _c = cast(&fx);
        let t = fx.seat("worker-1", agent, T);
        paint(&t, &screen);
        let r = fx.text(M, &t, "\u{1b}[200~기동 지침\u{1b}[201~", json!({"authoritative": true}));
        let msg = r["error"]["message"].as_str().unwrap_or("");
        assert!(msg.contains(cys::MSG_TYPING_GUARD) && msg.contains("[draft_gate:modal]"), "{name}: 큐로 넘길 답이 아니다: {r}");
        assert_eq!(t.submit_assoc.lock().unwrap().len(), 0, "{name}: 보류로 남아 Return 이 짝지어진다");
        assert_eq!(fx.bytes(&t), b"", "{name}");
    }
}

/// (master#a26d62b8 1) 「창이면 쓰지 마라」 표를 실은 순환 글 = 거절 그대로(바이트 0 · 큐 0) · 창이 닫힌 뒤 다시 보내면 한 번만 배달.
#[test]
fn r17_cycle_text_is_refused_as_before_and_a_resend_is_delivered_once() {
    for (name, agent, screen) in dialogs() {
        let fx = fx("r17c");
        let _c = cast(&fx);
        let t = fx.seat("worker-1", agent, T);
        paint(&t, &screen);
        let send = || fx.text(M, &t, "[CYCLE] 저장", json!({"authoritative": true, "refuse_on_approval": true}));
        let r = send();
        refused_clean(&fx, &t, &r, name);
        let k = fx.rpc(M, "surface.send_key", json!({"surface_id": t.id, "key": "Return", "authoritative": true, "refuse_on_approval": true}));
        refused_clean(&fx, &t, &k, name);
        if agent == "codex" { paint_at(&t, CODEX_READY, Some((37, 3))) } else { show_composer(&t, "") }
        assert_eq!(send()["ok"], json!(true), "{name}");
        let k = fx.rpc(M, "surface.send_key", json!({"surface_id": t.id, "key": "Return", "authoritative": true, "refuse_on_approval": true}));
        assert_eq!(k["ok"], json!(true), "{name}: {k}");
        let got = String::from_utf8_lossy(&fx.bytes(&t)).into_owned();
        assert_eq!((got.matches("[CYCLE] 저장").count(), got.matches('\r').count()), (1, 1), "{name}: {got:?}");
        assert!(queue(&t).is_empty(), "{name}");
    }
}

// ───────────────────────────── R14 · R18 ─────────────────────────────

/// 입력칸에 데몬이 방금 넣은 「1. …」 글이 있을 뿐이면 창으로 보지 않는다(모든 키) · 같은 글 아래 진짜 창이면 바이트 0.
#[test]
fn r14_r18_our_own_numbered_draft_is_not_a_dialog_but_a_real_one_below_is() {
    let fx = fx("r18");
    let _c = cast(&fx);
    let body = "1. 다음 작업";
    let t = fx.seat("worker-1", "claude", T);
    for (key, want) in [("Return", &b"\r"[..]), ("C-u", b"\x15"), ("Escape", b"\x1b"), ("C-c", b"\x03")] {
        show_composer(&t, body);
        t.inject_track.note_body(body, None);
        let r = fx.key(M, &t, key);
        assert_eq!(r["ok"], json!(true), "{key}: 우리 글인데 막았다: {r}");
        assert_eq!(fx.bytes(&t), want, "{key}");
    }
    // 같은 본문 아래에 진짜 창(커서는 입력칸 그대로)
    let (scr, cur) = composer(body);
    let below = format!("{scr}\n Trust this folder?\n\n ❯ No, exit\n   Yes, I trust this folder\n\n enter to confirm · esc to cancel\n");
    for key in ["Return", "C-u", "Escape", "C-c"] {
        paint_at(&t, &below, Some(cur));
        t.inject_track.note_body(body, None);
        let r = fx.key(M, &t, key);
        refused_clean(&fx, &t, &r, key);
    }
    // 대조: 우리가 넣지 않은 「1. …」 = 선택 창으로 본다(종전 판독 그대로).
    show_composer(&t, "1. 남의 글");
    let r = fx.key(M, &t, "C-u");
    refused_clean(&fx, &t, &r, "우리 글 아님");
}

// ───────────────────────────── R20 ─────────────────────────────

/// (처분 1 · codex r1 1) 창이 없을 때 보류된 글 → 창이 뜬 뒤의 Return: 창에 바이트 0 · 글은 **그 요청 안에서** 큐로 한 번. 보류 기한(60초) 직전에
/// 와도 같다. 옛 명령줄이 `--queued Return` 을 다시 보내도 늘지 않는다.
#[test]
fn r20_a_body_held_before_the_dialog_goes_to_the_queue_in_the_same_request() {
    for (name, agent, screen) in dialogs() {
        for (authoritative, held_ms) in [(false, 0), (true, 0), (false, 59_500)] {
            let fx = fx("r20");
            let _c = cast(&fx);
            let t = fx.seat("worker-1", agent, T);
            let what = format!("{name} · 권위 {authoritative} · 보류 {held_ms}ms");
            if agent == "codex" { paint_at(&t, CODEX_READY, Some((37, 3))) } else { show_composer(&t, "") }
            let h = fx.text(M, &t, "보류된 글", json!({"authoritative": authoritative}));
            assert_eq!(h["result"]["held"], json!("awaiting_submit"), "{what}: 전제: {h}");
            t.submit_assoc.lock().unwrap().backdate(Duration::from_millis(held_ms));
            paint(&t, &screen);
            let r = fx.rpc(M, "surface.send_key", json!({"surface_id": t.id, "key": "Return", "authoritative": authoritative}));
            assert_eq!((&r["ok"], &r["result"]["queued"], &r["result"]["queued_reason"]), (&json!(true), &json!(true), &json!("dialog")), "{what}: {r}");
            assert_eq!(fx.bytes(&t), b"", "{what}: 창에 바이트가 닿았다");
            assert_eq!((t.submit_assoc.lock().unwrap().len(), queue(&t)), (0, vec!["보류된 글".to_string()]), "{what}: 글은 큐에 한 번");
            // 옛 명령줄의 재전송 · 자격 있는 답하기 키 — 큐는 그대로 하나.
            let r = fx.rpc(M, "surface.send_key", json!({"surface_id": t.id, "key": "Return", "queued": true}));
            refused(&r, &what);
            let r = fx.answer(M, &t, "Return", "");
            assert_eq!(r["ok"], json!(true), "{what}: {r}");
            assert_eq!((fx.bytes(&t), queue(&t).len()), (b"\r".to_vec(), 1), "{what}");
        }
    }
}

/// (처분 2 · codex r1 2) 「창이면 쓰지 마라」 를 실은 Return 이 거절되면 짝 맞춘 글은 미배달로 끝난다 — 되살아나 다음 Return 에 실리지 않는다.
#[test]
fn r20_a_refused_cycle_body_ends_undelivered_and_is_not_revived() {
    let fx = fx("r20c");
    let _c = cast(&fx);
    let t = fx.seat("worker-1", "claude", T);
    show_composer(&t, "");
    let h = fx.text(M, &t, "[CYCLE] 저장", json!({"authoritative": true}));
    assert_eq!(h["result"]["held"], json!("awaiting_submit"), "전제: {h}");
    paint(&t, ASK);
    let r = fx.rpc(M, "surface.send_key", json!({"surface_id": t.id, "key": "Return", "authoritative": true, "refuse_on_approval": true}));
    refused_clean(&fx, &t, &r, "순환 Return");
    assert_eq!(t.submit_assoc.lock().unwrap().len(), 0, "거절된 순환 글이 보류로 되살아났다");
    let gone = fx.events("surface.submit_undelivered");
    assert_eq!(gone.iter().filter(|e| e["payload"]["reason"] == json!("refused_on_approval")).count(), 1, "{gone:?}");
    show_composer(&t, "");
    fx.key(M, &t, "Return");
    assert!(!String::from_utf8_lossy(&fx.bytes(&t)).contains("CYCLE"), "뒤의 Return 이 거절된 글을 실었다");
}

// ───────────────────────────── R9 · R21 ─────────────────────────────

/// 좌석을 만든 프로세스는 기동 중 신뢰 창만 표 없이 넘긴다 · 기동이 끝난 뒤의 허락·질문 창은 못 누른다.
#[test]
fn r9_r21_the_creator_passes_only_the_boot_trust_dialog() {
    let fx = fx("r21");
    let me = std::process::id();
    let t = fx.seat("worker-1", "claude", T);
    fx.daemon.create_caller.lock().unwrap().insert(t.id, (me, crate::state::peer_start_time(me), crate::state::now_epoch()));
    let trust = || {
        paint(&t, "");
        t.parser.lock().unwrap().process(TRUST_KNOWN);
    };
    paint(&t, TRUST);
    for (key, want) in [("Down", &b"\x1b[B"[..]), ("Return", b"\r")] {
        let r = fx.rpc(me, "surface.send_key", json!({"surface_id": t.id, "key": key, "authoritative": true}));
        assert_eq!(r["ok"], json!(true), "2.1.356 신뢰 창 · {key}: {r}");
        assert_eq!(fx.bytes(&t), want, "{key}");
    }
    trust();
    for (key, want) in [("Down", &b"\x1b[B"[..]), ("Return", b"\r")] {
        let r = fx.rpc(me, "surface.send_key", json!({"surface_id": t.id, "key": key, "authoritative": true}));
        assert_eq!(r["ok"], json!(true), "신뢰 창 · {key}: {r}");
        assert_eq!(fx.bytes(&t), want, "{key}");
    }
    // 신뢰 창이라도 그 두 키 밖은 안 된다.
    let r = fx.key(me, &t, "C-c");
    refused_clean(&fx, &t, &r, "신뢰 창 · C-c");
    for (name, scr) in [("허락 창", BASH), ("질문 창", ASK)] {
        paint(&t, scr);
        for key in ["Return", "Down"] {
            let r = fx.rpc(me, "surface.send_key", json!({"surface_id": t.id, "key": key, "authoritative": true}));
            refused_clean(&fx, &t, &r, &format!("{name} · {key}"));
        }
    }
    // 첫 각성이 끝난 좌석 = 기동 끝 → 신뢰 창 그림이 떠도 안 된다.
    *t.awakened_at.lock().unwrap() = Some(crate::state::now_epoch());
    trust();
    let r = fx.key(me, &t, "Return");
    refused_clean(&fx, &t, &r, "기동이 끝난 좌석");
}

// ───────────────────────────── 이음매(TICKET=cysr-1125-seamfix-1224) ─────────────────────────────

/// 큐와 관문이 같은 눈으로 창을 본다 — 권유 창(커서 = 입력칸 · 실물 꼴)에서는 둘 다 서고, 창의 안내 줄을 인용한 답에서는 둘 다 지나간다.
/// 관문 스위치를 끄면 둘 다 1.1.24 의 판독이다.
#[test]
fn seam_the_queue_reads_a_dialog_with_the_same_eyes_as_the_gate() {
    let fx = fx("seam-eyes");
    let quoted = |foot: &str| CODEX_READY.replace("• I’ll run that exact command.", &format!("• 창 아래에 {foot} 이라고 적혀 있습니다."));
    let mut bad = Vec::new();
    for (name, scr, gate, want) in [
        ("권유 창", CODEX_RECAP.to_string(), "1", true),
        ("평소 화면", CODEX_READY.to_string(), "1", false),
        ("안내 줄 인용(옛 대문자)", quoted("Enter to confirm · Esc to cancel"), "1", false),
        ("안내 줄 인용(새 소문자)", quoted("enter to confirm · esc to cancel"), "1", false),
        ("권유 창 · 스위치 끔", CODEX_RECAP.to_string(), "0", false),
        ("안내 줄 인용(옛 대문자) · 스위치 끔", quoted("Enter to confirm · Esc to cancel"), "0", true),
    ] {
        let _sw = cys::pack::EnvGuard::set("CYS_ANSWER_GATE", gate);
        let t = fx.seat("worker-1", "codex", T);
        paint_at(&t, &scr, Some((37, 3)));
        let queue = crate::governance::queue_modal_blocked_now(&fx.daemon, &t);
        let eyes = crate::governance::seat_modal_foreground(&t);
        if queue != want || eyes != want {
            bad.push(format!("{name}: 큐 {queue} · 관문 {eyes} · 바라는 값 {want}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// (독립 읽기 899 · B1) codex 의 빈 입력칸(안내 문구) 위에 남은 옛 글이 번호·`Yes` 로 시작해도 창이 아니다 — 깃발 없는 키와 글이 그대로 간다.
/// 커서가 입력칸에 없으면(창을 그리는 중일 수 있음) 큐와 관문이 같은 답을 내고 · 관문 스위치를 끄면 종전 판독이다. 1.1.29(883ca4feb)부터 가로줄에 싸인 입력칸 위의 옛 번호 줄은
/// 뒤에 답이 이어졌으면 커서가 딴 데 있어도 창이 아니다(codex_seat_does_not_read_an_old_numbered_question_as_a_window). 진짜 허락 창·권유 창은 r6_… 와 seam_… 이 본다.
#[test]
fn b1_an_old_line_above_the_empty_codex_composer_is_not_a_dialog() {
    let fx = fx("b1old");
    let _c = cast(&fx);
    let mine = CODEX_READY.lines().find(|l| l.starts_with("› Run")).unwrap();
    let said = |line: &str| CODEX_READY.replace(mine, line);
    let mut bad = Vec::new();
    for (name, scr) in [
        ("번호로 시작한 글", said("› 1. src/a.rs 를 검토하라")),
        ("숫자 하나", said("› 1")),
        ("Yes", said("› Yes")),
        ("답 본문의 옛 줄", CODEX_READY.replace("• I’ll run that exact command.", "• 앞에서 이렇게 고르셨습니다.\n› 1. Yes, proceed")),
        ("답 본문의 선택지", CODEX_READY.replace("• I’ll run that exact command.", "• 고를 것은 둘입니다.\n  1. Yes, proceed\n  2. No")),
    ] {
        let input = (scr.lines().position(|l| l.starts_with("› Ask")).unwrap() as u16 + 1, 3);
        for (at, gate, dialog) in [(input, "1", false), ((20, 3), "1", true), (input, "0", true)] {
            let _sw = cys::pack::EnvGuard::set("CYS_ANSWER_GATE", gate);
            let t = fx.seat("worker-1", "codex", T);
            paint_at(&t, &scr, Some(at));
            let (queue, eyes) = (crate::governance::queue_modal_blocked_now(&fx.daemon, &t), crate::governance::seat_modal_foreground(&t));
            // 커서가 밖이거나 스위치를 끈 줄은 「고침이 넓어지지 않았다」 만 본다 — 전부터 창이 아니던 화면은 셈하지 않는다.
            if !dialog && (queue || eyes) || dialog && queue != eyes {
                bad.push(format!("{name} · 커서 {at:?} · 스위치 {gate}: 큐 {queue} · 관문 {eyes}"));
            }
            if dialog && name == "번호로 시작한 글" && eyes != (gate == "0") {
                bad.push(format!("{name} · 커서 {at:?} · 스위치 {gate}: 관문 {eyes}"));
            }
            if !dialog {
                for (key, want) in [("Escape", &b"\x1b"[..]), ("Return", b"\r")] {
                    let r = fx.key(W, &t, key);
                    if r["ok"] != json!(true) || fx.bytes(&t) != want {
                        bad.push(format!("{name} · {key}: {}", r["error"]["code"]));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// (독립 읽기 899 · S1) 기본 소켓이 아닌 데몬의 거절 안내는 늘 그 소켓을 적는다 — 그대로 치면 본부의 같은 번호 좌석에 Return 이 갔다.
#[test]
fn s1_the_refusal_names_the_socket_of_a_daemon_that_is_not_the_default() {
    let fx = fx("s1sock");
    let _c = cast(&fx);
    let t = fx.seat("worker-1", "claude", T);
    paint(&t, BASH);
    let r = fx.key(M, &t, "Return");
    let said = r["error"]["message"].as_str().unwrap();
    let sock = fx.daemon.socket_path.display().to_string();
    assert!(said.contains(&format!("cys --socket {sock} send-key --operator")), "{said}");
}

/// 창을 읽는 함수는 하나다 — 데몬 제품 코드에서 옛 판독(`readiness::modal_foreground`)을 바로 부르는 곳은 둘뿐: 그 하나(`obs_modal_foreground`)의 안과,
/// 마커를 모르는 좌석(`no_marker_gate` · 관측할 입력칸이 없어 그 함수를 못 쓴다). 새 자리가 생기면 붉다 → 그 자리도 `obs_modal_foreground` 를 부르게 고친다.
#[test]
fn seam_only_one_reader_calls_the_old_dialog_check() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin/cysd");
    let mut got = Vec::new();
    for f in std::fs::read_dir(dir).unwrap() {
        let f = f.unwrap();
        let name = f.file_name().into_string().unwrap();
        if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
            continue;
        }
        let src = std::fs::read_to_string(f.path()).unwrap().replace("\r\n", "\n");
        let prod = &src[..src.find("#[cfg(test)]\nmod ").unwrap_or(src.len())];
        let mut owner = String::new();
        for l in prod.lines() {
            let head = l.trim_start_matches("pub(crate) ").trim_start_matches("pub ");
            if let Some(rest) = head.strip_prefix("fn ") {
                owner = rest.split(['(', '<']).next().unwrap().to_string();
            }
            if !l.trim_start().starts_with("//") && l.contains("readiness::modal_foreground(") {
                got.push(format!("{name}:{owner}"));
            }
        }
    }
    got.sort();
    assert_eq!(got, ["governance.rs:no_marker_gate", "governance.rs:obs_modal_foreground"]);
}

// ───────────────────────────── 입력 표시를 모르는 좌석(TICKET=cysr-1126-approve-1224) ─────────────────────────────

/// codex 0.179.0 실물(`--no-alt-screen` · 빈 HOME · 가짜 API). 본문이 번호로 시작하는 옛 질문이 남은 평소 화면도 함께.
const CODEX_WINDOWS: [(&str, &str); 6] = [
    ("승인 창(넓음)", include_str!("testdata/answer_gate/codex_0_179_approval_120x40.txt")),
    ("승인 창(좁음)", include_str!("testdata/answer_gate/codex_0_179_approval_44x24.txt")),
    ("승인 창(10행)", include_str!("testdata/answer_gate/codex_0_179_approval_120x10.txt")),
    ("권한 고르기 창", include_str!("testdata/answer_gate/codex_0_179_permissions_120x24.txt")),
    ("승인 창(앞 티켓 자료)", CODEX_APPROVAL),
    ("권유 창", CODEX_RECAP),
];
const CODEX_NUMBERED_HISTORY: &str = include_str!("testdata/answer_gate/codex_0_179_idle_numbered_history_120x24.txt");

/// 어떤 에이전트인지 모르는 좌석(손으로 띄운 codex · 맨 셸).
fn unknown_seat(fx: &Fx, role: &str) -> Arc<Surface> {
    let t = fx.seat(role, "claude", T);
    *t.agent_meta.lock().unwrap() = None;
    t
}

/// 큐의 글이 codex 창 위로 들어가지 않는다 — 글 뒤에는 Return 이 붙으므로 「1. Yes, proceed」 를 누르게 된다. 창이 닫히면 그 글이 간다.
/// 대조: 평소 화면에서는 종전대로 배달된다(번호로 시작하는 옛 질문이 남아 있어도).
#[test]
fn unknown_seat_queue_does_not_type_over_a_codex_window() {
    let fx = fx("unknown-queue");
    let mut bad = Vec::new();
    let mut i = 0;
    let mut deliver = |scr: &str| {
        i += 1;
        let t = unknown_seat(&fx, &format!("worker-{i}"));
        paint(&t, scr);
        let r = fx.rpc(M, "surface.send_text", json!({"surface_id": t.id, "text": "다음 일감", "queued": true}));
        assert_eq!(r["ok"], json!(true), "{r}");
        *t.last_output.lock().unwrap() = Instant::now() - Duration::from_secs(60);
        let r = fx.rpc(M, "queue.deliver", json!({"surface_id": t.id}));
        std::thread::sleep(Duration::from_millis(900));
        (t.clone(), r, String::from_utf8_lossy(&fx.bytes(&t)).into_owned())
    };
    for (name, scr) in CODEX_WINDOWS {
        let (t, r, got) = deliver(scr);
        if !got.is_empty() || queue(&t).len() != 1 {
            bad.push(format!("{name}: 창 위에 {got:?} 를 썼다 · 큐 {} · {r}", queue(&t).len()));
        }
    }
    for (name, scr) in [("평소 화면", CODEX_READY), ("번호로 시작하는 옛 질문", CODEX_NUMBERED_HISTORY), ("맨 셸", "$ ls\nbuild  src\n$ ")] {
        let (t, r, got) = deliver(scr);
        if !(got.contains("다음 일감") && got.ends_with('\r')) || !queue(&t).is_empty() {
            bad.push(format!("{name}: 배달되지 않았다 — {got:?} · {r}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn unknown_seat_knows_the_codex_markers_of_the_pack() {
    let embed = cys::pack::PACK_ALL.iter().find(|(r, _)| *r == "agents.json").map(|(_, c)| *c).expect("임베드 agents.json");
    let v: Value = serde_json::from_str(embed).unwrap();
    assert_eq!(v["codex"]["prompt_marker"], json!(crate::governance::CODEX_MARKERS));
}

/// 저장소의 화면 기록 전부.
fn recorded_screens() -> Vec<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for d in ["bin/cysd/testdata", "bin/cysd/testdata/answer_gate", "bin/cysd/testdata/fleet_normal_screens", "testdata/composer_borderless"] {
        for f in std::fs::read_dir(root.join(d)).unwrap() {
            let f = f.unwrap().path();
            if f.extension().is_some_and(|x| x == "txt" || x == "raw") {
                files.push(f);
            }
        }
    }
    files.sort();
    files
}

/// 저장소의 모든 화면 기록 × 표시를 모르는 좌석 — 창이면 서고, 평소 화면이면 지나간다. 표는 `--nocapture` 로 본다(관문 끔 = 1.1.25 의 판독).
#[test]
fn unknown_seat_reads_every_recorded_screen() {
    let fx = fx("unknown-table");
    let t = unknown_seat(&fx, "worker-1");
    let files = recorded_screens();
    let held = |f: &std::path::Path, gate: &str| {
        let _sw = cys::pack::EnvGuard::set("CYS_ANSWER_GATE", gate);
        let raw = std::fs::read(f).unwrap();
        paint(&t, "");
        if f.extension().unwrap() == "raw" {
            t.parser.lock().unwrap().process(&raw);
        } else {
            paint(&t, &String::from_utf8(raw).unwrap());
        }
        crate::governance::no_marker_gate_now(&fx.daemon, &t).is_some()
    };
    // 아직 못 보는 claude 첫 실행 창 셋(1.1.25 와 같음 · 이 티켓 밖). 보게 되면 이 목록에서 뺀다.
    let unseen = ["claude_2_1_280_first_run_oauth_14rows.raw", "claude_2_1_280_first_run_oauth_40rows.raw", "claude_2_1_356_theme.txt"];
    let mut bad = Vec::new();
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let normal = f.parent().unwrap().ends_with("fleet_normal_screens")
            || f.parent().unwrap().ends_with("composer_borderless")
            || ["idle", "ready", "dismissed", "scrolled"].iter().any(|w| name.contains(w));
        let (before, after) = (held(f, "0"), held(f, "1"));
        println!("표\t{name}\t{}\t{}\t{}", if normal { "평소" } else { "창" }, if before { "막음" } else { "지나감" }, if after { "막음" } else { "지나감" });
        if unseen.contains(&name.as_str()) {
            assert!(!after, "{name}: 이제 막는다 — 목록에서 뺀다");
        } else if after == normal && !(normal && before) {
            bad.push(format!("{name}: 평소 {normal} · 막음 {after}(전 {before})"));
        }
    }
    assert!(files.len() > 90, "화면 기록 {}장", files.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// 창이 아닌 것을 창으로 읽지 않는다 — 답이 창의 안내 줄이나 선택지를 옮겨 적은 화면 · `›` 를 쓰는 셸.
#[test]
fn unknown_seat_does_not_hold_on_text_about_a_codex_window() {
    let fx = fx("unknown-quote");
    let t = unknown_seat(&fx, "worker-1");
    let window = "› 1. Yes, proceed (y)\n  2. No (esc)\n\n  Press enter to confirm or esc to cancel";
    let answer = |body: &str| CODEX_READY.replace("• I’ll run that exact command.", &format!("• 창은 이렇게 생겼습니다.\n\n{body}"));
    for (name, scr) in [
        ("답이 창을 통째로 옮김", answer(window)),
        ("답이 권유 창 안내를 옮김", answer("  ↑↓ choose · enter select · esc dismiss")),
        ("지나간 창 뒤의 셸", format!("{window}\n\n$ make\nok\n\n$ ")),
        ("창에서 죽고 셸만 남음", format!("{window}\n$ ")),
        ("› 를 쓰는 셸", "› cat note.txt\npress enter to go on\n› ".into()),
        ("› 를 쓰는 셸의 출력", "› cat note.txt\nenter the building\nand sit down".into()),
        ("center 라는 말", "› ls\n  a.css\n\n  text-align: center".into()),
    ] {
        paint(&t, &scr);
        assert_eq!(crate::governance::no_marker_gate_now(&fx.daemon, &t), None, "{name}");
    }
}

// ───────────────────────────── 등록된 codex 좌석의 번호 질문(TICKET=cysr-1126-approve-1224 · master#1b5b7166) ─────────────────────────────

/// 사람이 「1. …」 로 시작하는 말을 보낸 뒤의 평소 화면은 창이 아니다 — 큐와 관문이 서지 않는다. 같은 질문이 위에 남은 채 뜬 진짜 창은 그대로 선다(codex 0.179.0 실물).
/// 창인지 확실하지 않으면(답이 아직 없음 · 입력칸 모양이 아님) 종전대로 선다. 관문 스위치를 끄면 종전 판독이다.
#[test]
fn codex_seat_does_not_read_an_old_numbered_question_as_a_window() {
    let fx = fx("codex-numbered");
    let idle = include_str!("testdata/answer_gate/codex_0_179_idle_numbered_history_120x40.txt");
    let win = include_str!("testdata/answer_gate/codex_0_179_approval_numbered_history_120x40.txt");
    let cut = |from: &str, to: &str| {
        let x = idle.replacen(from, to, 1);
        assert_ne!(x, idle, "{from}");
        x
    };
    let rule = "─".repeat(120);
    let mut bad = Vec::new();
    for (name, scr, cursor, gate, want) in [
        ("넓은 좌석", idle.to_string(), Some((37, 3)), "1", false),
        ("좁은 좌석", include_str!("testdata/answer_gate/codex_0_179_idle_numbered_history_44x24.txt").into(), Some((20, 3)), "1", false),
        ("쓰다 만 글이 있음", include_str!("testdata/answer_gate/codex_0_179_idle_numbered_history_draft_120x40.txt").into(), Some((37, 11)), "1", false),
        ("스위치 끔", idle.into(), Some((37, 3)), "0", true),
        ("진짜 승인 창", win.into(), Some((39, 2)), "1", true),
        ("진짜 승인 창 · 커서가 딴 데", win.into(), Some((1, 1)), "1", true),
        ("진짜 승인 창(좁음)", include_str!("testdata/answer_gate/codex_0_179_approval_numbered_history_44x24.txt").into(), Some((1, 1)), "1", true),
        ("진짜 권한 고르기 창", include_str!("testdata/answer_gate/codex_0_179_permissions_numbered_history_120x40.txt").into(), Some((1, 1)), "1", true),
        // 아래는 커서가 빈 입력칸 밖일 때다 — 그 안이면 안내 문구를 보는 판독(`old_text_above_composer`)이 먼저 창이 아니라고 한다(b1_… 이 봄).
        // 확실하지 않은 것 — 답 뒤에 고르기 묶음이 입력칸 위에 뜬 꼴 · 아직 답이 없음 · 입력칸을 싸는 줄이 없음 · 맨 아래 표시가 번호 선택지
        ("입력칸 위의 번호 창", cut("  Worked for", "› 1. Watch now\n  2. Not now\n\n  Worked for"), Some((39, 3)), "1", true),
        ("답이 아직 없음", cut("• 알겠습니다.", "  알겠습니다."), Some((1, 1)), "1", true),
        ("가로줄 없는 입력칸", idle.replace(&rule, ""), Some((1, 1)), "1", true),
        ("입력칸 자리에 번호 선택지", cut("› Ask Codex to do anything", "› 1. Yes, proceed (y)"), Some((1, 1)), "1", true),
        ("다른 표시의 번호 줄", cut("  Worked for", "❯ 1. Yes\n  Worked for"), Some((1, 1)), "1", true),
    ] {
        let _sw = cys::pack::EnvGuard::set("CYS_ANSWER_GATE", gate);
        let t = fx.seat("worker-1", "codex", T);
        paint_at(&t, &scr, cursor);
        let (queue, eyes) = (crate::governance::queue_modal_blocked_now(&fx.daemon, &t), crate::governance::seat_modal_foreground(&t));
        if queue != want || eyes != want || (gate == "1" && crate::governance::seat_dialog_visible(&fx.daemon, &t) != want) {
            bad.push(format!("{name}: 큐 {queue} · 전경 {eyes} · 관문 {} · 바라는 값 {want}", crate::governance::seat_dialog_visible(&fx.daemon, &t)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// 모든 화면 기록 × 등록된 좌석(파일 이름의 에이전트) — codex 의 창은 모두 서고 평소 화면은 모두 지나간다. 표(`--nocapture`)를 고치기 전후로 견준다.
#[test]
fn registered_seat_reads_every_recorded_screen() {
    let fx = fx("registered-table");
    let (codex, claude) = (fx.seat("worker-1", "codex", T), fx.seat("worker-2", "claude", T + 1));
    let mut bad = Vec::new();
    for f in recorded_screens() {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let is_codex = name.starts_with("codex");
        let t = if is_codex { &codex } else { &claude };
        paint(t, "");
        let raw = std::fs::read(&f).unwrap();
        if name.ends_with(".raw") {
            t.parser.lock().unwrap().process(&raw);
        } else {
            paint(t, &String::from_utf8(raw).unwrap());
        }
        let held = crate::governance::seat_modal_foreground(t);
        println!("등록표\t{name}\t{}\t{}", if held { "막음" } else { "지나감" }, if crate::governance::seat_dialog_visible(&fx.daemon, t) { "막음" } else { "지나감" });
        if is_codex && held == ["idle", "ready", "bare"].iter().any(|w| name.contains(w)) {
            bad.push(format!("{name}: 막음 {held}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
