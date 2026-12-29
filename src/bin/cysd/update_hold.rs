//! ★1.1.8 U2 — 데몬 쪽 정비 모드 · 보류 로그 · 재생 · 부팅 가드(설계 AUTO-UPDATE-118 §3-3 · §3-11 · 3R 신규 BLOCK 1).
//!
//! - `update.quiesce{txn, ttl_secs}` = 트랜잭션 잠금 소유자 토큰(`txn_id:epoch`)이 맞을 때만 정비 모드 진입 · 좌석 세대 토큰을 돌려준다.
//!   그 동안 사람이 아닌 입력 배달(`surface.send_text`·`surface.send_key` Return·`--queued`)은 보류 로그에 fsync 뒤 ACK(`held:true`) ·
//!   정기 작업 발화 정지. TTL 이 지나면 데몬이 스스로 푼다(러너가 죽어도 함대가 멈춰 있지 않게).
//! - 재생은 워치독 틱이 한다(정비 모드가 아닐 때 · 대상 좌석이 살아 있을 때) — 규칙·원자성 근거 = lib `update::quiesce` 머리 주석.
//!   ★1.1.29(TICKET=cysr1129-hold-1229): 갱신 폴더는 본부와 부서 데몬이 함께 본다 → 맡은 줄에 데몬과 정비 번호를 적고 **그 데몬만** 되돌린다. 받을 좌석마다
//!   따로 나아간다(한 좌석이 없다고 남의 글이 서지 않는다). 돌아올 수 없는 좌석 앞 글과 만료된 글은 「못 전함」 으로 끝내고 알림 한 건을 띄운다.
//! - 부팅 가드: 비종결 저널 + 잠금 쥔 러너 없음 / 저널 손상 → 좌석·세션을 만들기 전에 「복구 대기」 rc 로 끝.

use crate::state::{Daemon, Surface};
use cys::update::{hold, quiesce};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

struct Q {
    txn_id: String,
    epoch: u64,
    gen: u64,
    until: Instant,
    /// 이 정비를 건 데몬의 표식([`owner_tag`]) — 맡는 줄에 적는다.
    tag: String,
    /// 시험 빌드만: 정비 모드를 건 시험 스레드 — 병렬로 도는 다른 시험의 send 가 보류되지 않게(전역 상태 격리).
    #[cfg(test)]
    owner: std::thread::ThreadId,
}

static QUIESCE: Mutex<Option<Q>> = Mutex::new(None);
static GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();
/// 재생 원장·보류 로그 쓰기를 한 손으로(정비 RPC·배달 훅·틱).
/// ★1.1.28 잠금 차례(TICKET=cysr-1128-delivery-fix-1226 H8): `pending_queue` → `input_gate` → `IO`. 배달은 큐를 쥔 채 장부에 적으므로, `IO` 를 쥔 채로는
/// 큐(와 큐를 잡는 `persist_queue_state`)를 부르지 않는다 — 거꾸로 부르면 둘이 서로를 기다리며 멈춘다.
static IO: Mutex<()> = Mutex::new(());
/// 재생은 한 번에 하나(틱 전체). 배달과 겹치지 않는 잠금이라 큐보다 먼저 잡아도 된다.
static REPLAY: Mutex<()> = Mutex::new(());
/// 이 데몬이 정비 해제를 받은 적이 있는가 — 갱신 도중 새로 뜬 데몬은 이때부터 재생한다([`quiesce::waits_for_txn`]).
static RELEASED: AtomicBool = AtomicBool::new(false);
/// 더 볼 것이 없던 때의 보류 로그 꼴(자리 · 본 데몬 · 길이 · 고친 때) — 그대로면 틱이 파일을 다시 읽지 않는다.
static SETTLED: Mutex<Option<LogStamp>> = Mutex::new(None);
/// 이 프로세스가 큐에 넣었거나 큐에서 본, 아직 표식을 못 적은(큐 파일이나 장부 쓰기 실패) 항목 id. **한 프로세스에서는 같은 글을 두 번 넣지 않는다** — 안 보여도
/// 주차 · 상속으로 옮기는 중이거나 사용자가 비운 것일 수 있다. 정말 사라졌으면 만료 때 「못 전함」 으로 알리고, 그 앞에 다시 뜨면 새 프로세스가 넣는다.
static UNMARKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// 지금 좌석에 쓰고 있는(결판 전) 항목 id — 장부의 `delivering` 이 앞 생애의 것인지 지금 것인지 가른다.
static INFLIGHT: Mutex<Vec<String>> = Mutex::new(Vec::new());
type LogStamp = (std::path::PathBuf, String, u64, Option<std::time::SystemTime>);

/// 새 줄의 받을 곳 머리. 1.1.28 이하는 `role:`·`sid:` 만 알아 이 줄을 건드리지 않는다 — 새로 뜨지 않은 옛 부서 데몬이 본부의 글을 가져가지 못한다.
const OWN_ROLE: &str = "own-role";
const OWN_SID: &str = "own-sid";

fn start() -> Instant {
    *START.get_or_init(Instant::now)
}

pub fn update_dir() -> Option<std::path::PathBuf> {
    cys::update::buildinfo::state_dir().ok()
}

/// 부팅 가드 — async_main 의 단일 인스턴스 게이트보다 **앞**(부수효과 0). 막히면 rc 75 로 끝.
pub fn boot_guard_or_exit() {
    let Some(dir) = update_dir() else { return };
    if let Some(why) = cys::update::runner::boot_blocked(&dir) {
        eprintln!("[cysd] 갱신 복구 대기 — {why} · 좌석을 만들지 않고 끝낸다(복구기가 종결한 뒤 다시 뜬다)");
        std::process::exit(cys::update::runner::RC_RECOVER_PENDING);
    }
}

/// 정비 모드 중인가(만료면 여기서 푼다).
pub fn quiesced() -> bool {
    let mut g = QUIESCE.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_ref() {
        #[cfg(test)]
        Some(q) if q.owner != std::thread::current().id() => false,
        Some(q) if Instant::now() < q.until => true,
        Some(_) => {
            *g = None;
            eprintln!("[cysd] 정비 모드 TTL 만료 — 스스로 해제(보류 로그는 다음 틱에 배달)");
            false
        }
        None => false,
    }
}

fn seat_tok(s: &Arc<Surface>) -> quiesce::SeatTok {
    let human = s.last_human_input.lock().unwrap().map(|t| t.saturating_duration_since(start()).as_millis() as u64);
    let working = match s.agent_status.lock().unwrap().as_ref() {
        Some(st) => Some(st.state == "working"),
        None if s.agent_meta.lock().unwrap().is_none() => Some(false),
        None => None,
    };
    // 잠금을 하나씩 — 구조체 식 안의 잠금은 식이 끝날 때까지 함께 쥐어지고, 배달은 큐를 쥔 채 역할을 읽는다(거꾸로 겹치면 둘 다 선다).
    let role = s.role.lock().unwrap().clone();
    let queue_len = s.pending_queue.lock().unwrap().len() as u64;
    quiesce::SeatTok {
        surface_id: s.id,
        role,
        output_gen: s.output_gen.load(Ordering::SeqCst),
        human_input_mono_ms: human,
        pending_input_bytes: s.pending_input_bytes.load(Ordering::Relaxed),
        queue_len,
        working,
    }
}

fn token(daemon: &Arc<Daemon>, txn_id: &str, gen: u64) -> quiesce::Token {
    let mut seats: Vec<quiesce::SeatTok> =
        daemon.surfaces.lock().unwrap().values().filter(|s| !s.exited.load(Ordering::Relaxed)).map(seat_tok).collect();
    seats.sort_by_key(|s| s.surface_id);
    let hold_seq = update_dir().and_then(|d| hold::last_seq_readonly(&d)).unwrap_or(0);
    quiesce::Token { txn_id: txn_id.to_string(), gen, hold_seq, seats }
}

/// ★2판(codex 1R C2 · 세대 승계): 지금 잠금 소유자로 검증된 토큰이 옛 세대의 정비 세션을 만나면 세션을 그 세대로 넘겨받는다
/// (복구기 = 죽은 러너의 세션을 `update.release` 로 풀 수 있게 — 최대 TTL 까지 남지 않음). 잠금 소유자는 언제나 하나라 옛 세션의
/// 주인은 이미 죽었다. 세션 파일도 같은 세대로 고친다(gen·from_hold_seq 그대로).
fn adopt_session(dir: &std::path::Path, tok: &cys::update::lock::Token) {
    let mut g = QUIESCE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(q) = g.as_mut() else { return };
    if q.txn_id == tok.txn_id && q.epoch == tok.epoch {
        return;
    }
    q.txn_id = tok.txn_id.clone();
    q.epoch = tok.epoch;
    if let Some(mut s) = quiesce::read_json::<quiesce::Session>(dir, quiesce::SESSION_FILE) {
        s.txn_id = tok.txn_id.clone();
        let _ = quiesce::write_json(dir, quiesce::SESSION_FILE, &s);
    }
}

/// `update.*` RPC. Err = (code, message).
pub fn rpc(daemon: &Arc<Daemon>, method: &str, params: &Value) -> Result<Value, (&'static str, String)> {
    let dir = update_dir().ok_or(("update_state_dir", "갱신 상태 폴더 판독 불가".to_string()))?;
    let txn = params.get("txn").and_then(Value::as_str).unwrap_or_default();
    let tok = quiesce::verify_owner_token(&dir, txn).map_err(|e| ("txn_busy", e))?;
    adopt_session(&dir, &tok);
    match method {
        // ★1.1.22 R3-4(TICKET=cysr-1122-gates-1202 · master#fd24a1fe): 정비 모드 **임대 갱신** — S6 끝(S7 직전)에 러너가 부른다.
        //   같은 txn·epoch·세대이고 **아직 만료 전**일 때만 기한을 다시 잡는다. 만료(스스로 해제됨)·데몬 재시작(정비 모드 없음)·세대 다름 =
        //   `quiesce_lost`(러너 S6 실패 = 보류) — 한 번이라도 풀렸던 임대는 이어 붙이지 않는다(그 사이 틱이 쐈을 수 있다).
        "update.quiesce" if params.get("renew_gen").is_some() => {
            let want = params.get("renew_gen").and_then(Value::as_u64).ok_or(("bad_params", "renew_gen 은 정수".to_string()))?;
            let ttl = params.get("ttl_secs").and_then(Value::as_u64).unwrap_or(quiesce::DEFAULT_TTL_SECS).clamp(60, 3600);
            let mut g = QUIESCE.lock().unwrap_or_else(|e| e.into_inner());
            match g.as_mut() {
                Some(q) if q.txn_id == tok.txn_id && q.epoch == tok.epoch && q.gen == want && Instant::now() < q.until => {
                    q.until = Instant::now() + Duration::from_secs(ttl);
                    Ok(json!({"renewed": true, "gen": want, "ttl_secs": ttl}))
                }
                _ => Err(("quiesce_lost", "정비 모드 임대를 잃음(만료·데몬 재시작·세대 다름) — 이번 갱신을 접는다".to_string())),
            }
        }
        "update.quiesce" => {
            let ttl = params.get("ttl_secs").and_then(Value::as_u64).unwrap_or(quiesce::DEFAULT_TTL_SECS).clamp(60, 3600);
            let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
            {
                let _io = IO.lock().unwrap_or_else(|e| e.into_inner());
                let recs = hold::records_readonly(&dir).map_err(|_| ("hold_log", "보류 로그 판독 불가".to_string()))?;
                let legacy = quiesce::read_json::<quiesce::Session>(&dir, quiesce::SESSION_FILE)
                    .and_then(|old| old.carry(quiesce::read_cursor(&dir).unwrap_or(0), &recs));
                let sess = quiesce::Session { txn_id: tok.txn_id.clone(), gen, from_hold_seq: recs.last().map_or(0, |r| r.hold_seq), legacy };
                quiesce::write_json(&dir, quiesce::SESSION_FILE, &sess).map_err(|e| ("io", e))?;
            }
            *QUIESCE.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(Q {
                    txn_id: tok.txn_id.clone(),
                    epoch: tok.epoch,
                    gen,
                    until: Instant::now() + Duration::from_secs(ttl),
                    tag: owner_tag(daemon),
                    #[cfg(test)]
                    owner: std::thread::current().id(),
                });
            daemon.bus.publish("update.quiesced", "update", None, json!({"gen": gen, "ttl_secs": ttl}));
            Ok(serde_json::to_value(token(daemon, &tok.txn_id, gen)).unwrap_or(Value::Null))
        }
        "update.seat_token" => {
            let gen = QUIESCE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|q| q.txn_id == tok.txn_id).map(|q| q.gen).unwrap_or(0);
            Ok(serde_json::to_value(token(daemon, &tok.txn_id, gen)).unwrap_or(Value::Null))
        }
        "update.release" => {
            RELEASED.store(true, Ordering::SeqCst);
            let mut g = QUIESCE.lock().unwrap_or_else(|e| e.into_inner());
            let was = g.as_ref().map(|q| q.txn_id == tok.txn_id && q.epoch == tok.epoch).unwrap_or(false);
            if was {
                *g = None;
            }
            drop(g);
            daemon.bus.publish("update.released", "update", None, json!({"released": was}));
            Ok(json!({"released": was}))
        }
        _ => Err(("unknown_method", method.to_string())),
    }
}

/// 사람이 아닌 입력 배달을 보류 로그로 돌린다. Some(응답 result) = 보류됨(호출자는 그대로 응답) · None = 정비 모드 아님(평소 경로).
/// 보류 로그 쓰기 실패 = Some(Err) — ACK 없이 「보류 안 됨」 오류(보낸 쪽이 다시 보낸다).
pub fn divert(s: &Arc<Surface>, kind: &str, body: &str) -> Option<Result<Value, String>> {
    if !quiesced() {
        return None;
    }
    let dir = match update_dir() {
        Some(d) => d,
        None => return Some(Err("update_quiesced: 갱신 상태 폴더 판독 불가".into())),
    };
    let (txn, owner) = QUIESCE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|q| (q.txn_id.clone(), q.tag.clone()))?; // 그 사이 풀렸으면 평소 경로
    // 재생 대상 = 역할(재기동 뒤 좌석 id 가 바뀐다 · 큐 WAL 의 재타겟 앵커와 같은 규칙) · 역할 없는 좌석 = 같은 데몬 안 id(입양된 좌석은 id 를 지킨다).
    let target = match s.role.lock().unwrap().clone() {
        Some(r) => format!("{OWN_ROLE}:{r}"),
        None => format!("{OWN_SID}:{}", s.id),
    };
    let _io = IO.lock().unwrap_or_else(|e| e.into_inner());
    let r = hold::HoldLog::open(&dir).and_then(|mut h| h.append_owned(&target, kind, body, now_wall(), &owner, &txn));
    Some(r.map(|ack| json!({"surface_id": s.id, "held": ack.held, "hold_seq": ack.hold_seq, "queued": true})))
}

fn now_wall() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// 정기 작업 발화 정지 판정(스케줄러 틱·run_now 게이트).
pub fn schedule_frozen() -> bool {
    quiesced()
}

/// 맡은 줄의 주인 표식 = 데몬의 소켓 자리(부서마다 다르고, 데몬이 다시 떠도 같다). 같은 자리의 다른 표기(맥 = 별칭 폴더 · 윈도우 = 파이프 이름의 대소문자와
/// 빗금)가 다른 주인으로 읽히지 않게 다듬는다.
fn owner_tag(daemon: &Daemon) -> String {
    let p = &daemon.socket_path;
    if cfg!(windows) {
        return p.to_string_lossy().replace('/', "\\").to_lowercase();
    }
    match (p.parent().and_then(|d| d.canonicalize().ok()), p.file_name()) {
        (Some(d), Some(n)) => d.join(n).to_string_lossy().into_owned(),
        _ => p.to_string_lossy().into_owned(),
    }
}

/// 대기 큐 어딘가(좌석 큐 · 복원 보존소 · 만료분 · 역할 주차분)에 서 있는 항목 id. 항목이 그 사이를 옮겨 다니므로 보존소를 쥔 채 좌석을 본다
/// (전역 잠금 차례 = 보존소 → 좌석 맵 → 좌석 큐 → 만료 큐 · `persist_queue_state` 와 같다).
fn queued_ids(daemon: &Daemon) -> HashSet<String> {
    let kept = daemon.restored_queue.lock().unwrap_or_else(|e| e.into_inner());
    let kept_expired = daemon.restored_expired.lock().unwrap_or_else(|e| e.into_inner());
    let mut ids: HashSet<String> = kept.iter().chain(kept_expired.iter()).filter_map(|r| r["id"].as_str().map(str::to_string)).collect();
    for s in daemon.surfaces.lock().unwrap().values() {
        ids.extend(s.pending_queue.lock().unwrap().iter().map(|e| e.id.clone()));
        ids.extend(s.expired_queue.lock().unwrap().iter().map(|e| e.id.clone()));
    }
    drop((kept, kept_expired));
    ids.extend(daemon.parked_queues.lock().unwrap().values().flat_map(|p| p.entries.iter().map(|e| e.id.clone())));
    ids
}

/// 못 전한 까닭.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lost {
    /// 역할 없는 좌석이 없어졌다 — 다시 떠도 같은 번호로 돌아오지 않는다.
    SeatGone,
    /// 받을 좌석을 기다리다 대기 글의 만료 시간을 넘겼다.
    TooOld,
    /// 1.1.28 이하가 이미 건너뛴 줄(정비 번호를 알 수 없다).
    Skipped,
}

/// 워치독 틱 — 정비 모드가 아니면 보류 로그 재생 ①(로그 → 배송 큐).
///
/// 한 줄의 끝 = 장부 표식(넣음 · 배달 중 · 전함 · 못 전함). 새 줄은 **장부로만** 판정한다 — 커서는 갱신기 관문이 읽는 앞머리 요약이고, 이 줄을 모르는 옛 판이
/// 커서를 넘겨 버렸을 수 있다. 꺼지는 자리마다: 큐 파일에 서기 앞 = 다시 넣음 · 선 뒤 표식 앞 = 큐에 있는 id 를 보고 안 넣음(한 번).
pub fn tick(daemon: &Arc<Daemon>) {
    if quiesced() {
        return;
    }
    let Some(dir) = update_dir() else { return };
    let Ok(meta) = std::fs::metadata(dir.join(hold::HOLD_FILE)) else { return };
    let me = owner_tag(daemon);
    let stamp: LogStamp = (dir.clone(), me.clone(), meta.len(), meta.modified().ok());
    if SETTLED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() == Some(&stamp) {
        return;
    }
    let _replay = REPLAY.lock().unwrap_or_else(|e| e.into_inner());
    let (recs, sess, cursor) = {
        let _io = IO.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(recs) = hold::records_readonly(&dir) else { return };
        (recs, quiesce::read_json::<quiesce::Session>(&dir, quiesce::SESSION_FILE), quiesce::read_cursor(&dir).unwrap_or(0))
    };
    // 표식 없는 줄(1.1.28 이하)은 본부의 것이다 — 갱신기는 정비를 본부 데몬에만 건다.
    let hq = !cys::is_dept_socket(&daemon.socket_path);
    let mine = |r: &hold::HoldRecord| r.owner.as_ref().map_or(hq, |o| *o == me);
    if !recs.iter().any(mine) {
        *SETTLED.lock().unwrap_or_else(|e| e.into_inner()) = Some(stamp); // 남의 글뿐 — 이 데몬은 이 파일에 아무것도 쓰지 않는다
        return;
    }
    // (장부 id · 정비 번호를 아는가). 번호 없는 줄인데 세션 파일도 없으면 어느 정비인지 가릴 수 없다 → 그대로 둔다(None).
    let id_of = |r: &hold::HoldRecord| -> Option<(String, bool)> {
        let txn = match &r.txn {
            Some(t) => Some(t.as_str()),
            None => sess.as_ref()?.legacy_txn(r.hold_seq),
        };
        Some((hold::queue_item_id(txn.unwrap_or("old"), r.hold_seq), txn.is_some()))
    };
    // 큐를 **먼저**, 장부를 나중에 읽는다 — 배달은 장부에 적은 뒤에야 큐에서 빼므로, 그 사이 빠진 항목은 장부에 보인다(두 번 넣지 않는다).
    let in_queue = queued_ids(daemon);
    let marks = {
        let _io = IO.lock().unwrap_or_else(|e| e.into_inner());
        quiesce::ledger_read(&dir)
    };
    let Ok(mut marks) = marks else { return };
    let settled = |marks: &quiesce::Ledger, r: &hold::HoldRecord| match id_of(r) {
        _ if r.txn.is_none() && r.hold_seq <= cursor => true,
        Some((id, true)) => marks.settled(&id),
        // 번호를 모르는 옛 줄이라도 다른 번호로 이미 넣은 자취가 있으면 끝난 것이다.
        _ => marks.last.keys().any(|k| k.ends_with(&format!(":{}", r.hold_seq))),
    };
    let open: Vec<&hold::HoldRecord> = recs.iter().filter(|r| mine(r) && !settled(&marks, r)).collect();
    // 갱신이 아직 안 끝났으면 넣지 않는다(되돌리면 큐 파일이 정비 앞의 것이 된다). 만료된 글의 알림만 한다.
    let held = !open.is_empty() && cys::update::lock::is_held(&dir) == Some(true);
    let waiting = !open.is_empty()
        && quiesce::waits_for_txn(
            cys::update::runner::boot_guard(&dir).is_some(),
            held,
            RELEASED.load(Ordering::SeqCst) || GEN.load(Ordering::SeqCst) > 0,
        );
    // Return 만 실린 줄의 나이 = 같은 곳 앞 줄(그 글)의 나이. 글만 만료돼 버려지고 Return 이 따로 가면 그 좌석에 남아 있던 다른 글을 제출한다.
    // 같은 정비 안에서만 잇는다(지난 정비의 글은 이 Return 의 글이 아니다).
    let txn_of = |r: &'_ hold::HoldRecord| r.txn.clone().or_else(|| sess.as_ref()?.legacy_txn(r.hold_seq).map(str::to_string));
    let mut born: HashMap<(&str, Option<&str>, Option<String>), i64> = HashMap::new();
    let mut age_from: HashMap<u64, i64> = HashMap::new();
    for r in recs.iter().filter(|r| r.txn.is_some() || r.hold_seq > cursor) {
        let b = born.entry((&r.target_surface_uuid, r.owner.as_deref(), txn_of(r))).or_insert(r.received_at);
        if r.kind != "send-key" {
            *b = r.received_at;
        }
        age_from.insert(r.hold_seq, *b);
    }
    let (now, ttl) = (now_wall(), crate::state::queue_ttl_default_secs() as i64);
    let surfaces: Vec<Arc<Surface>> = daemon.surfaces.lock().unwrap().values().filter(|s| !s.exited.load(Ordering::Relaxed)).cloned().collect();
    // 역할의 임자는 역할표가 정한다 — 넘겨준 옛 좌석에도 역할 글자가 남을 수 있다(표에 없으면 좌석의 글자로).
    let role_owner = |name: &str| daemon.roles.lock().unwrap().get(name).copied();
    // 받을 좌석은 이 틱에 한 번만 정한다 — 도중에 뜬 좌석이 앞 글 없이 뒤 글만 받지 않게.
    let mut seats: HashMap<&str, Option<Arc<Surface>>> = HashMap::new();
    let (mut entered, mut lost): (Vec<String>, Vec<(&hold::HoldRecord, String, Lost)>) = (Vec::new(), Vec::new());
    let mut pushed = 0usize;
    let mut unmarked_all = UNMARKED.lock().unwrap_or_else(|e| e.into_inner());
    let unmarked = unmarked_all.get_or_insert_with(HashSet::new);
    for r in &open {
        let Some((id, known)) = id_of(r) else { continue };
        if !known {
            lost.push((r, id, Lost::Skipped));
            continue;
        }
        if !quiesce::needs_ingest(&id, &in_queue, &marks) {
            if waiting {
                continue;
            }
            unmarked.insert(id.clone());
            entered.push(id); // 큐에는 있는데 표식을 못 적은 줄(그 뒤 다시 떴거나, 앞 틱의 쓰기가 실패)
            continue;
        }
        let (by_role, name) = match r.target_surface_uuid.split_once(':') {
            Some(("role" | OWN_ROLE, n)) => (true, n),
            Some(("sid" | OWN_SID, n)) => (false, n),
            _ => continue, // 모르는 꼴(더 새 판의 줄) — 그대로 둔다
        };
        let seat = seats.entry(&r.target_surface_uuid).or_insert_with(|| {
            let id = if by_role { role_owner(name) } else { name.parse().ok() };
            surfaces.iter().find(|s| id.map_or_else(|| s.role.lock().unwrap().as_deref() == Some(name), |id| s.id == id)).cloned()
        });
        if waiting && held {
            continue; // 갱신기가 돌고 있다 — 지금 띄운 알림도 되돌리기가 지운다. 끝난 뒤에 정한다
        } else if ttl > 0 && now - age_from[&r.hold_seq] >= ttl {
            lost.push((r, id, Lost::TooOld));
        } else if waiting || (unmarked.contains(&id) && (by_role || seat.is_some())) {
            continue;
        } else if let Some(s) = seat {
            let text = if r.kind == "send-key" { String::new() } else { r.body.clone() };
            let mut e = daemon.next_queue_entry(text, Some("update-hold".into()), quiesce::ORIGIN);
            e.id = id.clone();
            // 좌석 맵을 쥔 채 넣는다 — 방금 닫힌 좌석은 큐를 이미 비웠으므로, 거기 넣으면 아무 자취 없이 사라진다(다음 틱이 다시 정한다).
            let map = daemon.surfaces.lock().unwrap();
            if !map.get(&s.id).is_some_and(|x| Arc::ptr_eq(x, s) && !x.exited.load(Ordering::Relaxed)) || (by_role && role_owner(name).is_some_and(|id| id != s.id)) {
                continue;
            }
            s.pending_queue.lock().unwrap().push_back(e);
            drop(map);
            unmarked.insert(id.clone());
            entered.push(id);
            pushed += 1;
        } else if !by_role {
            lost.push((r, id, Lost::SeatGone));
        } // 역할 좌석 = 아직 안 떴다(복원 중) → 다음 틱에 다시. 뒤의 다른 좌석 글은 그대로 간다
    }
    let touched = !entered.is_empty() || !lost.is_empty();
    if !entered.is_empty() {
        daemon.persist_queue_state();
        // ACK 재독(§3-3 ①): 큐 파일을 **다시 읽어** 실제로 선 id 에만 표식을 적는다. 그 사이 배달된 것은 아래에서 다시 읽는 장부에 보이고, 좌석과 함께 사라진 것은
        // 표식 없이 남아 다음에 다시 정한다.
        let on_disk = if daemon.queue_wal_durable() { wal_ids(daemon) } else { HashSet::new() };
        entered.retain(|id| on_disk.contains(id));
    }
    let io = IO.lock().unwrap_or_else(|e| e.into_inner());
    if touched {
        let Some(now_marks) = mark_ingested(&dir, &entered) else { return };
        marks = now_marks;
        // 표식을 먼저 적고 알린다 — 거꾸로면 장부를 못 쓰는 동안 틱마다 같은 알림이 쌓인다(그 사이 꺼지면 알림만 빠지고 글과 장부는 남는다).
        lost.retain(|(_, id, _)| quiesce::ledger_append(&dir, id, quiesce::Mark::Undeliverable).is_ok());
        lost.iter().for_each(|(_, id, _)| marks.note(id, quiesce::Mark::Undeliverable));
    }
    unmarked.retain(|id| !marks.closed(id));
    drop(unmarked_all);
    let upto = recs.iter().take_while(|r| r.hold_seq <= cursor || settled(&marks, r)).last().map_or(0, |r| r.hold_seq);
    let cursor_ok = upto <= cursor || quiesce::write_cursor(&dir, upto).is_ok();
    if cursor_ok && recs.iter().filter(|r| mine(r)).all(|r| settled(&marks, r)) && upto >= recs.iter().rfind(|r| mine(r)).map_or(0, |r| r.hold_seq) {
        *SETTLED.lock().unwrap_or_else(|e| e.into_inner()) = Some(stamp);
    }
    drop(io);
    if pushed > 0 || upto > cursor {
        daemon.bus.publish("update.hold_replayed", "update", None, json!({"pushed": pushed, "upto": upto.max(cursor)}));
    }
    tell_lost(daemon, &dir, &lost);
}

/// 큐 파일에 선 것을 확인한 항목에 「넣음」 을 적고 지금 장부를 돌려준다(`IO` 를 쥐고 부른다 · None = 장부 판독 불가). 장부를 **다시 읽고** 끝나지 않은 것에만
/// 적는다 — 배달이 그 사이 적은 `delivering` 을 덮으면, 그때 꺼진 글을 다시 보낸다.
fn mark_ingested(dir: &std::path::Path, ids: &[String]) -> Option<quiesce::Ledger> {
    let mut marks = quiesce::ledger_read(dir).ok()?;
    for id in ids {
        if !marks.settled(id) && quiesce::ledger_append(dir, id, quiesce::Mark::Ingested).is_ok() {
            marks.note(id, quiesce::Mark::Ingested);
        }
    }
    Some(marks)
}

/// 큐 파일에 서 있는 항목 id(활성 · 만료).
fn wal_ids(daemon: &Daemon) -> HashSet<String> {
    let dir = crate::state::state_dir(&daemon.socket_path);
    ["queue-state.json", "queue-expired.json"]
        .iter()
        .filter_map(|n| serde_json::from_slice::<Vec<Value>>(&std::fs::read(dir.join(n)).ok()?).ok())
        .flatten()
        .filter_map(|r| r["id"].as_str().map(str::to_string))
        .collect()
}

/// 못 전한 글을 한 건으로 알린다(글 본문은 싣지 않고 남은 자리를 알려 준다). Return 만 실린 줄은 세지 않는다.
fn tell_lost(daemon: &Arc<Daemon>, dir: &std::path::Path, lost: &[(&hold::HoldRecord, String, Lost)]) {
    if lost.is_empty() {
        return;
    }
    let file = dir.join(hold::HOLD_FILE);
    let texts: Vec<&(&hold::HoldRecord, String, Lost)> = lost.iter().filter(|(r, _, _)| r.kind != "send-key").collect();
    let seqs: Vec<u64> = texts.iter().map(|(r, _, _)| r.hold_seq).collect();
    daemon.bus.publish("update.hold_undeliverable", "update", None, json!({"hold_seqs": seqs, "file": file.display().to_string()}));
    if texts.is_empty() {
        return;
    }
    let mut why: Vec<String> = Vec::new();
    for (r, _, l) in &texts {
        let who = match r.target_surface_uuid.split_once(':') {
            Some(("role" | OWN_ROLE, name)) => format!("{name} 창"),
            _ => "역할 없는 창".to_string(),
        };
        let line = match l {
            Lost::SeatGone => format!("{who}이 닫혀 다시 돌아오지 않음"),
            Lost::TooOld => format!("{who} 앞 글이 너무 오래 기다림"),
            Lost::Skipped => format!("앞선 판이 {who} 앞 글을 건너뜀"),
        };
        if !why.contains(&line) {
            why.push(line);
        }
    }
    let nums = seqs.iter().map(u64::to_string).collect::<Vec<_>>().join(" · ");
    let body = format!(
        "프로그램을 새 판으로 바꾸는 동안 맡아 둔 글 {}건을 전하지 못했습니다({}). 글은 지우지 않았습니다. {} 파일에서 hold_seq 가 {nums} 인 줄에 있습니다. 필요하면 다시 보내 주세요.",
        texts.len(),
        why.join(" · "),
        file.display()
    );
    daemon.push_feed_notification("warn", "전하지 못한 글이 있습니다", &body, None);
}

/// 재생 ② 주입 표지 — 주입 직전에 머리부터 이어진 보류 재생 항목 전부(병합 배달에 함께 실릴 수 있는 것)를 원장 `delivering` 으로 적고,
/// 이 값이 사라질 때 [`HoldMark::delivered`] 가 불리지 않았으면 `aborted`(주입 안 됨 = 다음 틱 재시도 허용)로 적는다.
pub struct HoldMark {
    ids: Vec<String>,
    done: bool,
}

impl HoldMark {
    /// 빈 표지 — 실린 보류 재생 항목이 없는 결판(1.1.11 편입 · 원작자 S-a 부분 쓰기 재개 실행: 첫 실행의 결판이 이미 표지를 끝냈다).
    pub fn empty() -> HoldMark {
        HoldMark { ids: vec![], done: false }
    }

    /// 인계 성공 — 실제로 실린 id 는 `delivered` · 표지만 하고 안 실린 것은 `aborted`.
    pub fn delivered(mut self, merged_ids: &[String]) {
        self.close(|id| if merged_ids.contains(id) { quiesce::Mark::Delivered } else { quiesce::Mark::Aborted });
    }

    /// 결판을 장부에 적고 「쓰는 중」 에서 뺀다(둘을 `IO` 하나로 — [`before_inject`] 가 그 사이를 보지 않게).
    fn close(&mut self, mark: impl Fn(&String) -> quiesce::Mark) {
        if std::mem::replace(&mut self.done, true) || self.ids.is_empty() {
            return;
        }
        let _io = IO.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(dir) = update_dir() {
            for id in &self.ids {
                let _ = quiesce::ledger_append(&dir, id, mark(id));
            }
        }
        INFLIGHT.lock().unwrap_or_else(|e| e.into_inner()).retain(|id| !self.ids.contains(id));
    }
}

impl Drop for HoldMark {
    fn drop(&mut self) {
        self.close(|_| quiesce::Mark::Aborted);
    }
}

/// 재생 ② 주입 직전 훅(deliver_head_locked 머리). None = 이번엔 주입하지 않는다(원장상 이미 주입했거나 애매 → 큐에서 빼고 보낸 쪽
/// 통지 · 최대 한 번) · Some(표지) = 진행.
/// ★2판(codex 1R C4): 여기서는 `delivering` 을 **쓰지 않는다** — 연속 보류 항목 전부를 선기록하면 선기록 직후 죽을 때 아직 고르지도
/// 주입하지도 않은 뒤 항목까지 재기동 후 `unconfirmed` 로 버려진다. 여기선 이미 표지된 항목(앞 생애의 delivering/delivered)만
/// 연속 보류 구간 **전체**에서 걸러 내고, 실제로 실릴 항목(`merged_ids`)이 정해진 뒤 [`HoldMark::mark_delivering`] 이 그것만 기록한다.
pub fn before_inject(daemon: &Arc<Daemon>, s: &Arc<Surface>) -> Option<HoldMark> {
    let heads: Vec<String> = s
        .pending_queue
        .lock()
        .unwrap()
        .iter()
        .take_while(|e| e.origin == quiesce::ORIGIN)
        .map(|e| e.id.clone())
        .collect();
    if heads.is_empty() {
        return Some(HoldMark { ids: vec![], done: false });
    }
    let dir = update_dir()?;
    let io = IO.lock().unwrap_or_else(|e| e.into_inner());
    let marks = quiesce::ledger_marks(&dir).ok()?; // 원장 판독 불가 = 애매 → 주입 안 함
    // 앞 배달이 아직 쓰는 중(결판 전) — 그 `delivering` 을 앞 생애의 것으로 읽어 큐에서 빼면, 쓰기 전에 취소됐을 때 글이 사라진다.
    if INFLIGHT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|id| heads.contains(id)) {
        return None;
    }
    let stale: Vec<(String, Option<quiesce::Mark>)> =
        heads.iter().filter(|id| !quiesce::may_inject(marks.get(*id).copied())).map(|id| (id.clone(), marks.get(id).copied())).collect();
    if stale.is_empty() {
        return Some(HoldMark { ids: vec![], done: false });
    }
    // 이미 delivering/delivered — 다시 보내지 않는다(delivering 이면 unconfirmed + 보낸 쪽 통지 · 큐에서 뺀다). 장부를 놓은 뒤에 큐를 잡는다.
    for (id, _) in stale.iter().filter(|(_, m)| *m == Some(quiesce::Mark::Delivering)) {
        let _ = quiesce::ledger_append(&dir, id, quiesce::Mark::Unconfirmed);
    }
    drop(io);
    s.pending_queue.lock().unwrap().retain(|e| !stale.iter().any(|(id, _)| *id == e.id));
    for (id, mark) in &stale {
        if *mark == Some(quiesce::Mark::Delivering) {
            daemon.bus.publish(
                "update.hold_unconfirmed",
                "update",
                Some(s.id),
                json!({"queue_entry_id": id, "hint": "갱신 중 보류된 입력 1건의 배달 여부를 확인할 수 없어 다시 보내지 않았습니다 — 필요하면 다시 보내 주세요"}),
            );
        }
    }
    daemon.persist_queue_state();
    None
}

impl HoldMark {
    /// ★2판 C4: 실제로 실릴 보류 항목(`hold_ids` = 병합이 고른 것 중 보류 출처)만 주입 직전에 durable `delivering` 으로 기록한다.
    /// 거짓 = 이번 주입 안 함(원장 판독·기록 실패 · 그사이 다른 경로가 표지함) — 이미 쓴 표지는 drop 이 `aborted` 로 닫는다.
    pub fn mark_delivering(&mut self, hold_ids: &[String]) -> bool {
        if hold_ids.is_empty() {
            return true;
        }
        let Some(dir) = update_dir() else { return false };
        let _io = IO.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(marks) = quiesce::ledger_marks(&dir) else { return false };
        for id in hold_ids {
            if !quiesce::may_inject(marks.get(id).copied()) {
                return false;
            }
            // 적기 전에 쥔다 — 적다가 실패해도(줄은 남고 fsync 만 실패할 수 있다) drop 이 `aborted` 로 닫는다.
            self.ids.push(id.clone());
            INFLIGHT.lock().unwrap_or_else(|e| e.into_inner()).push(id.clone());
            if quiesce::ledger_append(&dir, id, quiesce::Mark::Delivering).is_err() {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_dir<T>(tag: &str, f: impl FnOnce(&std::path::Path) -> T) -> T {
        let d = std::env::temp_dir().join(format!("cysd-u2-hold-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let _l = crate::governance::PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _g = crate::governance::ReapEnvGuard::set(&[("CYS_UPDATE_STATE_DIR", d.to_str().unwrap())]);
        f(&d)
    }

    /// ★1.1.8 U2 4판(codex 3R M3 dispatch): 설치판 stop_seats 표지 = **실 RPC dispatch** 의 `surface.create` 가 거부(새 좌석 0 · 오류 코드
    /// `update.installed_revoked_stop_seats`) — 3판 시험은 `seats_stopped()` 판정까지만 봤다.
    #[test]
    fn surface_create_dispatch_refuses_new_seat_under_stop_seats_marker() {
        with_dir("stopseats", |dir| {
            let sock = dir.join("d");
            std::fs::create_dir_all(&sock).unwrap();
            let daemon = Daemon::new(sock.join("cysd.sock"));
            let seq = cys::update::buildinfo::release_seq();
            quiesce::write_json(dir, cys::update::runner::SEATS_STOP_FILE, &json!({"release_seq": seq, "at": 1})).unwrap();
            let req = cys::Request { id: json!(1), method: "surface.create".into(), params: json!({"command": "sleep 30"}) };
            let crate::handlers::Reply::Single(r) = crate::handlers::dispatch(&daemon, req, None) else { panic!("single") };
            assert!(r.to_string().contains("update.installed_revoked_stop_seats"), "{r}");
            assert!(daemon.surfaces.lock().unwrap().is_empty(), "새 좌석 0");
        });
    }

    #[test]
    fn quiesce_requires_owner_token_holds_sends_and_replays_after_release() {
        with_dir("q", |dir| {
            let sock = dir.join("d");
            std::fs::create_dir_all(&sock).unwrap();
            let daemon = Daemon::new(sock.join("cysd.sock"));
            let s = daemon.create_surface(None, Some("sleep 30".into()), None, None, 24, 80).expect("surface");
            *s.role.lock().unwrap() = Some("worker-x".into());
            daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
            // 토큰 없음·틀림 = 거부
            assert_eq!(rpc(&daemon, "update.quiesce", &json!({"txn": "zz"})).unwrap_err().0, "txn_busy");
            let g = cys::update::lock::acquire(dir, "runner").unwrap();
            let t = g.token().render();
            let tok = rpc(&daemon, "update.quiesce", &json!({"txn": t, "ttl_secs": 600})).unwrap();
            assert_eq!(tok["seats"].as_array().unwrap().len(), 1);
            assert!(quiesced() && schedule_frozen());
            // 정비 모드 중 = 보류(ACK 뒤 내구)
            let r = divert(&s, "send", "안녕").unwrap().unwrap();
            assert_eq!((r["held"].as_bool(), r["hold_seq"].as_u64()), (Some(true), Some(1)));
            assert_eq!(divert(&s, "send", "둘").unwrap().unwrap()["hold_seq"].as_u64(), Some(2));
            assert!(s.pending_queue.lock().unwrap().is_empty(), "보류 중 배달 0");
            tick(&daemon);
            assert!(s.pending_queue.lock().unwrap().is_empty(), "정비 모드 중 재생 0");
            assert_eq!(rpc(&daemon, "update.release", &json!({"txn": t})).unwrap()["released"], true);
            assert!(divert(&s, "send", "x").is_none(), "해제 뒤 = 평소 경로");
            tick(&daemon);
            tick(&daemon); // 두 번 돌려도 한 번만
            let q: Vec<_> = s.pending_queue.lock().unwrap().iter().map(|e| (e.id.clone(), e.text.clone(), e.origin.clone())).collect();
            assert_eq!(q.len(), 2, "{q:?}");
            assert!(q[0].0.starts_with("hold:") && q[0].1 == "안녕" && q[0].2 == quiesce::ORIGIN);
            // 주입 직전 훅: before_inject 는 아무것도 선기록하지 않는다 → 실제로 실린 항목(병합이 첫 건만 골랐다고 치자)만 delivering
            let mut m = before_inject(&daemon, &s).expect("진행");
            assert!(quiesce::ledger_marks(dir).unwrap().values().filter(|m| **m == quiesce::Mark::Ingested).count() == 2, "★2판 C4: 고르기 전 `delivering` 선기록 0");
            assert!(m.mark_delivering(&[q[0].0.clone()]));
            std::mem::forget(m); // 주입 도중 멈춤(표지 delivering 만 남음)
            assert!(before_inject(&daemon, &s).is_none() && s.pending_queue.lock().unwrap().len() == 2, "쓰는 중인 글을 앞 생애의 것으로 읽어 큐에서 뺐다");
            INFLIGHT.lock().unwrap().clear(); // 그대로 죽고 새로 뜸
            assert!(before_inject(&daemon, &s).is_none(), "delivering 남은 항목 = 다시 안 보냄");
            let left: Vec<String> = s.pending_queue.lock().unwrap().iter().map(|e| e.id.clone()).collect();
            assert_eq!(left, vec![q[1].0.clone()], "★2판 C4: 고르지 않은 둘째 건은 unconfirmed 로 버려지지 않는다");
            let mut m2 = before_inject(&daemon, &s).expect("둘째 건 = 주입 가능");
            assert!(m2.mark_delivering(&[q[1].0.clone()]));
            m2.delivered(&[q[1].0.clone()]);
            drop(g);
            let _ = daemon;
        });
        *QUIESCE.lock().unwrap() = None;
    }

    // ── ★1.1.29(TICKET=cysr1129-hold-1229) 줄의 주인 · 좌석마다 따로 · 못 전한 글 ──

    fn daemon_at(dir: &std::path::Path, lane: &str) -> Arc<Daemon> {
        let d = dir.join(lane);
        std::fs::create_dir_all(&d).unwrap();
        Daemon::new(d.join("cysd.sock"))
    }

    fn seat(daemon: &Arc<Daemon>, role: Option<&str>) -> Arc<Surface> {
        let s = daemon.create_surface(None, Some("sleep 60".into()), None, role.map(str::to_string), 24, 80).expect("surface");
        daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
        s
    }

    fn queued(s: &Arc<Surface>) -> Vec<String> {
        s.pending_queue.lock().unwrap().iter().map(|e| e.text.clone()).collect()
    }

    fn lost_cards(daemon: &Arc<Daemon>) -> Vec<String> {
        daemon.feed_items.lock().unwrap().iter().filter(|i| i.title == "전하지 못한 글이 있습니다").map(|i| i.body.clone()).collect()
    }

    /// 정비 한 바퀴 — 그 안에서 `f` 가 글을 맡긴다. 끝나면 잠금도 풀린다.
    fn maintenance(dir: &std::path::Path, daemon: &Arc<Daemon>, f: impl FnOnce()) {
        let g = cys::update::lock::acquire(dir, "runner").unwrap();
        let t = g.token().render();
        rpc(daemon, "update.quiesce", &json!({"txn": t, "ttl_secs": 600})).unwrap();
        f();
        rpc(daemon, "update.release", &json!({"txn": t})).unwrap();
    }

    fn hold_text(s: &Arc<Surface>, text: &str) {
        divert(s, "send", text).unwrap().unwrap();
        divert(s, "send-key", "").unwrap().unwrap();
    }

    /// 데몬이 새로 뜬 꼴 — 프로세스 안의 기억을 지운다.
    fn forget_process() {
        *SETTLED.lock().unwrap() = None;
        *UNMARKED.lock().unwrap() = None;
        INFLIGHT.lock().unwrap().clear();
    }

    /// 갱신이 되돌려질 수 있는 동안에는 넣지 않는다(러너가 죽어 잠금이 풀렸어도 · 이 데몬이 정비를 걸었어도). 기록이 끝나면 넣는다.
    #[test]
    fn nothing_enters_the_queue_while_the_update_can_still_roll_back() {
        with_dir("rollback", |dir| {
            let hq = daemon_at(dir, "cys");
            let w = seat(&hq, Some("worker"));
            maintenance(dir, &hq, || hold_text(&w, "글"));
            let targets: Vec<String> = hold::records_readonly(dir).unwrap().into_iter().map(|r| r.target_surface_uuid).collect();
            assert!(targets.iter().all(|t| !t.starts_with("role:") && !t.starts_with("sid:")), "안 꺼진 옛 부서 데몬이 제 것으로 읽는 글자다: {targets:?}");
            std::fs::write(dir.join("journal.json"), b"{broken").unwrap();
            assert!(cys::update::runner::boot_guard(dir).is_some());
            tick(&hq);
            assert!(queued(&w).is_empty() && !dir.join(quiesce::LEDGER_FILE).exists(), "되돌릴 수 있는데 넣었다");
            // 끝내 안 끝나면 만료 때 알린다(소리 없이 붙들고 있지 않는다)
            let ttl = crate::state::queue_ttl_default_secs() as i64;
            hold::HoldLog::open(dir).unwrap().append_owned("own-role:worker", "send", "묵은 글", now_wall() - ttl, &owner_tag(&hq), "zz").unwrap();
            tick(&hq);
            assert_eq!((queued(&w).len(), lost_cards(&hq).len()), (0, 1));
            std::fs::remove_file(dir.join("journal.json")).unwrap();
            tick(&hq);
            assert_eq!(queued(&w), ["글", ""]);
        });
        *QUIESCE.lock().unwrap() = None;
    }

    /// 넣고 표식을 못 적은 채 좌석이 끝나 글이 주차 · 상속되는 틈에도 또 넣지 않는다. 배달이 적은 표식은 「넣음」 으로 덮이지 않는다. 배달이 취소된 글은,
    /// 큐 파일에 선 적이 없으면 다시 뜬 뒤 간다.
    #[test]
    fn a_text_in_transit_is_not_entered_twice_and_a_cancelled_one_is_not_forgotten() {
        with_dir("transit", |dir| {
            let hq = daemon_at(dir, "cys");
            let w = seat(&hq, Some("worker"));
            maintenance(dir, &hq, || {
                divert(&w, "send", "글").unwrap().unwrap();
            });
            let wal = crate::state::state_dir(&hq.socket_path).join("queue-state.json");
            let _ = std::fs::remove_file(&wal);
            std::fs::create_dir_all(wal.join("x")).unwrap(); // 큐 파일을 못 씀
            tick(&hq);
            let moving = w.pending_queue.lock().unwrap().pop_front().expect("넣음");
            assert!(!dir.join(quiesce::LEDGER_FILE).exists());
            let id = moving.id.clone();
            crate::state::park_queue_for_role(&hq, "worker", w.id, vec![moving]);
            assert!(queued_ids(&hq).contains(&id), "주차분을 못 봄");
            tick(&hq);
            let parked = hq.parked_queues.lock().unwrap().remove("worker").unwrap(); // 상속이 꺼내 들고 아직 안 넣은 틈
            tick(&hq);
            assert!(queued(&w).is_empty(), "옮기는 중인 글을 또 넣었다");
            assert!(!dir.join(quiesce::LEDGER_FILE).exists(), "큐 파일에 선 적 없는 글을 넣음으로 적었다");
            drop(parked); // 정말 사라졌어도 이 프로세스는 또 넣지 않고(사용자가 비운 것일 수 있다), 새로 뜬 프로세스가 넣는다
            tick(&hq);
            assert!(queued(&w).is_empty());
            forget_process();
            tick(&hq);
            assert_eq!(queued(&w), ["글"], "디스크에 선 적 없이 사라진 글을 잊었다");
            w.pending_queue.lock().unwrap().clear();
            // 배달 취소 → 꺼짐(큐 파일에 선 적 없음)
            std::fs::remove_dir_all(&wal).unwrap();
            let _ = std::fs::remove_file(dir.join(quiesce::LEDGER_FILE));
            quiesce::ledger_append(dir, &id, quiesce::Mark::Delivering).unwrap();
            quiesce::ledger_append(dir, &id, quiesce::Mark::Aborted).unwrap();
            forget_process();
            tick(&hq);
            assert_eq!(queued(&w), ["글"], "한 글자도 안 쓴 글을 버렸다");
            quiesce::ledger_append(dir, &id, quiesce::Mark::Delivering).unwrap();
            mark_ingested(dir, &[id.clone()]).unwrap();
            assert_eq!(quiesce::ledger_marks(dir).unwrap()[&id], quiesce::Mark::Delivering, "배달 중 표식을 덮었다");
        });
        *QUIESCE.lock().unwrap() = None;
    }

    /// 틱이 도는 사이 역할이 넘어갔으면 지금 임자에게 — 넘겨준 옛 좌석에 역할 글자가 남아 있어도.
    #[test]
    fn a_role_text_goes_to_the_seat_that_owns_the_role_now() {
        with_dir("moved", |dir| {
            let hq = daemon_at(dir, "cys");
            // 좌석 맵의 차례는 정해져 있지 않다 — 우연히 맞지 않게 여섯 역할로
            let pairs: Vec<_> = (0..6).map(|n| (format!("w{n}"), seat(&hq, Some(&format!("w{n}"))), seat(&hq, None))).collect();
            maintenance(dir, &hq, || pairs.iter().for_each(|(_, old, _)| hold_text(old, "글")));
            for (role, _, new) in &pairs {
                *new.role.lock().unwrap() = Some(role.clone());
                hq.roles.lock().unwrap().insert(role.clone(), new.id);
            }
            tick(&hq);
            for (role, old, new) in &pairs {
                assert_eq!((queued(old).len(), queued(new).len()), (0, 2), "{role}");
            }
        });
        *QUIESCE.lock().unwrap() = None;
    }

    /// 같은 자리의 다른 표기는 같은 주인이다.
    #[cfg(unix)]
    #[test]
    fn a_socket_alias_is_the_same_owner() {
        with_dir("alias", |dir| {
            let hq = daemon_at(dir, "cys");
            std::os::unix::fs::symlink(dir.join("cys"), dir.join("link")).unwrap();
            let again = Daemon::new(dir.join("link").join("cysd.sock"));
            assert_eq!(owner_tag(&hq), owner_tag(&again));
            assert_ne!(owner_tag(&hq), owner_tag(&daemon_at(dir, "cys-dept-a")));
        });
    }

    /// 본부가 맡은 글은 본부만 되돌린다 — 부서에 같은 역할 · 같은 번호의 좌석이 있어도. 1.1.28 이하가 적은 표식 없는 줄도 본부의 것이다.
    #[test]
    fn only_the_daemon_that_held_a_text_replays_it() {
        with_dir("owner", |dir| {
            let (hq, dept) = (daemon_at(dir, "cys"), daemon_at(dir, "cys-dept-a"));
            let (h, d, n) = (seat(&hq, Some("worker")), seat(&dept, Some("worker")), seat(&dept, None));
            // 옛 판의 줄: 역할 좌석 앞 하나 · 부서의 역할 없는 좌석과 번호가 같은 하나
            quiesce::write_json(dir, quiesce::SESSION_FILE, &json!({"txn_id": "aa", "gen": 1, "from_hold_seq": 0})).unwrap();
            let mut log = hold::HoldLog::open(dir).unwrap();
            log.append("role:worker", "send", "옛 줄", now_wall()).unwrap();
            log.append(&format!("sid:{}", n.id), "send", "옛 번호 줄", now_wall()).unwrap();
            tick(&dept);
            assert!(quiesce::read_cursor(dir).is_none() && !dir.join(quiesce::LEDGER_FILE).exists(), "부서는 이 폴더에 아무것도 쓰지 않는다");
            maintenance(dir, &hq, || hold_text(&h, "새 줄"));
            tick(&dept);
            assert_eq!((queued(&d), queued(&n)), (vec![], vec![]), "부서가 본부의 글을 가져갔다");
            tick(&hq);
            assert_eq!(queued(&h), ["옛 줄", "새 줄", ""], "옛 정비의 글이 새 정비에 버려졌거나 차례가 바뀌었다");
            assert_eq!(h.pending_queue.lock().unwrap()[0].id, "hold:aa:1", "옛 줄은 옛 정비 번호 그대로(이미 넣은 자취와 맞게)");
            // 거꾸로 부서가 맡은 글은 부서만
            maintenance(dir, &dept, || hold_text(&d, "부서 줄"));
            tick(&hq);
            tick(&dept);
            assert_eq!((queued(&h).len(), queued(&d)), (3, vec!["부서 줄".to_string(), String::new()]));
        });
        *QUIESCE.lock().unwrap() = None;
    }

    /// 역할 없는 좌석이 사라졌으면 그 글만 「못 전함」 으로 끝내고 한 번 알린다. 아직 안 뜬 역할 좌석의 글은 기다리되 남의 글을 막지 않고, 새 정비를 지나도 남는다.
    #[test]
    fn a_missing_seat_never_blocks_or_drops_the_texts_of_other_seats() {
        with_dir("missing", |dir| {
            let hq = daemon_at(dir, "cys");
            let (none, late, w, live) = (seat(&hq, None), seat(&hq, Some("late")), seat(&hq, Some("worker")), seat(&hq, None));
            maintenance(dir, &hq, || {
                hold_text(&none, "비밀 본문");
                hold_text(&late, "늦는 글");
                hold_text(&w, "일꾼 글");
                hold_text(&live, "산 창 글");
            });
            for s in [&none, &late] {
                hq.surfaces.lock().unwrap().remove(&s.id);
            }
            tick(&hq);
            assert_eq!((queued(&w), queued(&live)), (vec!["일꾼 글".to_string(), String::new()], vec!["산 창 글".to_string(), String::new()]));
            let cards = lost_cards(&hq);
            assert_eq!(cards.len(), 1, "{cards:?}");
            assert!(cards[0].contains("글 1건") && cards[0].contains("hold_seq 가 1 인") && cards[0].contains(hold::HOLD_FILE) && !cards[0].contains("비밀"), "{}", cards[0]);
            assert_eq!(quiesce::read_cursor(dir), Some(2), "관문이 읽는 커서는 아직 안 간 줄 앞에서 선다");
            maintenance(dir, &hq, || hold_text(&w, "다음 글"));
            tick(&hq);
            assert_eq!(queued(&w).len(), 4);
            quiesce::write_cursor(dir, 10).unwrap(); // 이 줄을 모르는 옛 판이 잠깐 돌며 커서를 끝까지 넘긴 꼴
            let back = seat(&hq, Some("late"));
            tick(&hq);
            tick(&hq);
            assert_eq!(queued(&back), ["늦는 글", ""], "새 정비가 기다리던 글을 버렸다");
            assert_eq!((lost_cards(&hq).len(), queued(&w).len(), quiesce::read_cursor(dir)), (1, 4, Some(10)), "두 번 넣거나 두 번 알렸다");
        });
        *QUIESCE.lock().unwrap() = None;
    }

    /// 대기 글의 만료 시간(6시간)을 넘긴 글은 좌석이 떠도 넣지 않고 알린다 — 그 글의 Return 도 함께 끝난다(따로 가면 창에 남은 다른 글을 제출한다).
    /// 옛 판이 이미 건너뛴 줄(정비 번호를 모름)도 조용히 묻지 않는다.
    #[test]
    fn stale_and_skipped_texts_end_with_a_notice_and_never_leave_a_lone_return() {
        with_dir("stale", |dir| {
            let hq = daemon_at(dir, "cys");
            let w = seat(&hq, Some("worker"));
            let ttl = crate::state::queue_ttl_default_secs() as i64;
            let me = owner_tag(&hq);
            let mut log = hold::HoldLog::open(dir).unwrap();
            log.append("role:worker", "send", "건너뛴 옛 글", now_wall()).unwrap();
            log.append("role:worker", "send", "자취 있는 옛 글", now_wall()).unwrap();
            quiesce::ledger_append(dir, "hold:zz:2", quiesce::Mark::Delivered).unwrap();
            quiesce::write_json(dir, quiesce::SESSION_FILE, &json!({"txn_id": "bb", "gen": 1, "from_hold_seq": 2})).unwrap();
            log.append_owned("own-role:worker", "send", "묵은 글", now_wall() - ttl - 1, &me, "bb").unwrap();
            log.append_owned("own-role:worker", "send-key", "", now_wall(), &me, "bb").unwrap();
            log.append_owned("own-role:worker", "send-key", "", now_wall(), &me, "cc").unwrap(); // 다음 정비의 홀로 선 Return
            log.append_owned("own-role:worker", "send", "새 글", now_wall(), &me, "cc").unwrap();
            log.append_owned("own-next:worker", "send", "더 새 판의 줄", now_wall(), &me, "bb").unwrap();
            tick(&hq);
            assert_eq!(queued(&w), ["", "새 글"], "묵은 글의 Return 은 빠지고 다음 정비의 Return 은 간다");
            let cards = lost_cards(&hq);
            assert!(cards.len() == 1 && cards[0].contains("글 2건") && cards[0].contains("1 · 3") && cards[0].contains("오래 기다림") && cards[0].contains("건너뜀"), "{cards:?}");
            assert_eq!(quiesce::read_cursor(dir), Some(6), "모르는 꼴의 줄은 그대로 둔다");
        });
    }

    /// 꺼지는 자리마다: ⓐ 큐 파일에 섰으나 표식 앞 = 다시 떠도 한 번 · ⓑ 배달 도중(표식 `delivering`) = 다시 안 보냄 · ⓒ 큐 파일을 못 씀 = 「넣음」 으로 적지 않음 ·
    /// ⓓ 장부를 못 씀 = 알림이 틱마다 쌓이지 않음.
    #[test]
    fn each_crash_point_ends_in_once_or_not_at_all_never_twice() {
        with_dir("crash", |dir| {
            let hq = daemon_at(dir, "cys");
            let w = seat(&hq, Some("worker"));
            maintenance(dir, &hq, || {
                divert(&w, "send", "하나").unwrap().unwrap();
                divert(&w, "send", "둘").unwrap().unwrap();
            });
            let wal = crate::state::state_dir(&hq.socket_path).join("queue-state.json");
            // ⓒ 큐 파일 자리가 막힘
            let _ = std::fs::remove_file(&wal);
            std::fs::create_dir_all(wal.join("x")).unwrap();
            tick(&hq);
            assert!(quiesce::ledger_marks(dir).unwrap().is_empty() && quiesce::read_cursor(dir).is_none(), "디스크에 안 선 글을 넣음으로 적었다");
            std::fs::remove_dir_all(&wal).unwrap();
            tick(&hq);
            assert_eq!((queued(&w).len(), quiesce::read_cursor(dir)), (2, Some(2)), "자리가 풀리면 두 번 넣지 않고 끝난다");
            // ⓐ 표식과 커서를 적기 전에 꺼진 꼴 → 새 데몬이 큐 파일에서 되살린 뒤
            std::fs::remove_file(dir.join(quiesce::LEDGER_FILE)).unwrap();
            std::fs::remove_file(dir.join(quiesce::INGESTED_FILE)).unwrap();
            let first = format!("hold:{}:1", quiesce::read_json::<quiesce::Session>(dir, quiesce::SESSION_FILE).unwrap().txn_id);
            drop(hq);
            forget_process();
            let again = daemon_at(dir, "cys");
            let w2 = seat(&again, Some("worker"));
            tick(&again); // 보존소에 있음(아직 좌석으로 안 옮김)
            assert!(queued(&w2).is_empty(), "큐 파일에서 되살린 글을 또 넣었다");
            again.rehome_restored_queue();
            tick(&again);
            assert_eq!(queued(&w2), ["하나", "둘"]);
            // ⓑ 첫 글을 쓰기 시작하고 꺼짐
            quiesce::ledger_append(dir, &first, quiesce::Mark::Delivering).unwrap();
            w2.pending_queue.lock().unwrap().clear();
            forget_process();
            tick(&again);
            assert!(queued(&w2).is_empty(), "쓰기 시작한 글을 다시 보냈다");
            // ⓓ 장부에 못 적음(읽히기는 함)
            maintenance(dir, &again, || hold_text(&seat(&again, None), "닫힌 창"));
            again.surfaces.lock().unwrap().retain(|_, s| s.role.lock().unwrap().is_some());
            let ledger = dir.join(quiesce::LEDGER_FILE);
            let mode = |ro: bool| {
                let mut p = std::fs::metadata(&ledger).unwrap().permissions();
                p.set_readonly(ro);
                std::fs::set_permissions(&ledger, p).unwrap();
            };
            mode(true);
            tick(&again);
            tick(&again);
            assert!(lost_cards(&again).is_empty(), "장부를 못 쓰는데 알림이 쌓인다");
            #[allow(clippy::permissions_set_readonly_false)]
            mode(false);
            tick(&again);
            tick(&again);
            assert_eq!(lost_cards(&again).len(), 1);
        });
        *QUIESCE.lock().unwrap() = None;
    }

    /// ★1.1.28(TICKET=cysr-1128-delivery-fix-1226 H8) 갱신 뒤 재생 틱과 강제 배달(`queue.deliver`)이 겹쳐도 서로를 기다리며 서지 않는다. 앞 기록의 좌석이 아직
    /// 안 떠서 틱마다 재생을 다시 보는 상태에서 둘을 함께 돌린다. 종전 = 틱은 장부 잠금을 쥔 채 큐를, 배달은 큐를 쥔 채 장부를 기다려 둘 다(감시 틱까지) 멈췄다.
    #[test]
    fn a_replay_tick_and_a_forced_delivery_do_not_wait_on_each_other() {
        with_dir("order", |dir| {
            let sock = dir.join("d");
            std::fs::create_dir_all(&sock).unwrap();
            let daemon = Daemon::new(sock.join("cysd.sock"));
            let seat = |role: &str| {
                let s = daemon.create_surface(None, Some("sleep 60".into()), None, Some(role.into()), 24, 80).expect("surface");
                daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
                s
            };
            let (gone, s) = (seat("worker-gone"), seat("worker-x"));
            let g = cys::update::lock::acquire(dir, "runner").unwrap();
            let t = g.token().render();
            rpc(&daemon, "update.quiesce", &json!({"txn": t, "ttl_secs": 600})).unwrap();
            divert(&gone, "send", "아직 안 뜬 좌석의 글").unwrap().unwrap();
            rpc(&daemon, "update.release", &json!({"txn": t})).unwrap();
            daemon.surfaces.lock().unwrap().remove(&gone.id);
            const N: usize = 4;
            for i in 0..N {
                s.pending_queue.lock().unwrap().push_back(daemon.next_queue_entry(format!("글 {i}"), None, quiesce::ORIGIN));
            }
            let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (tx, rx) = std::sync::mpsc::channel();
            let (d, st, tk) = (daemon.clone(), stop.clone(), tx.clone());
            std::thread::spawn(move || {
                let mut n = 0u64;
                while !st.load(Ordering::Relaxed) {
                    tick(&d);
                    n += 1;
                }
                let _ = tk.send(("틱", n));
            });
            let (d, st, q) = (daemon.clone(), stop.clone(), s.clone());
            std::thread::spawn(move || {
                let mut n = 0u64;
                while !q.pending_queue.lock().unwrap().is_empty() {
                    n += crate::governance::deliver_head_locked(&d, &q, true, false, None, None, None, None).is_some() as u64;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                st.store(true, Ordering::Relaxed);
                let _ = tx.send(("배달", n));
            });
            let mut done = Vec::new();
            for _ in 0..2 {
                match rx.recv_timeout(std::time::Duration::from_secs(45)) {
                    Ok(x) => done.push(x),
                    Err(_) => panic!("재생 틱과 배달이 서로를 기다리며 멈췄다(끝난 것 {done:?} · 장부 잠김 {} · 큐 잠김 {})", IO.try_lock().is_err(), s.pending_queue.try_lock().is_err()),
                }
            }
            assert!(done.iter().all(|(_, n)| *n > 0), "{done:?}");
            drop(g);
        });
        *QUIESCE.lock().unwrap() = None;
    }

    /// ★codex 1.1.25 1R 2절: 순환의 `/clear`(비우고 제출 + 창이면 거절)는 정비 중에 보류하지 않고 거절한다 — 정비가 끝난 뒤 늦게 들어가면 그 사이의
    /// 대화를 비운다. 거절만 붙은 글(비운 뒤의 지침 재주입 · 저장 지시)과 보통 글은 지금처럼 보류했다 전한다.
    #[test]
    fn a_cycle_clear_is_refused_not_held_during_maintenance() {
        with_dir("clear", |dir| {
            let sock = dir.join("d");
            std::fs::create_dir_all(&sock).unwrap();
            let daemon = Daemon::new(sock.join("cysd.sock"));
            let s = daemon.create_surface(None, Some("sleep 30".into()), None, None, 24, 80).expect("surface");
            daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
            let g = cys::update::lock::acquire(dir, "runner").unwrap();
            let t = g.token().render();
            rpc(&daemon, "update.quiesce", &json!({"txn": t, "ttl_secs": 600})).unwrap();
            let send = |text: &str, flags: &[&str]| {
                let mut params = json!({"surface_id": s.id, "text": text, "quiet": true});
                flags.iter().for_each(|k| params[*k] = json!(true));
                let req = cys::Request { id: json!(1), method: "surface.send_text".into(), params };
                let crate::handlers::Reply::Single(r) = crate::handlers::dispatch(&daemon, req, None) else { panic!("single") };
                r
            };
            let r = send("/clear", &["clear_first", "refuse_on_approval"]);
            assert_eq!((&r["ok"], &r["error"]["code"]), (&json!(false), &json!("update_quiesced")), "{r}");
            for (seq, flags) in [(1, &["refuse_on_approval"][..]), (2, &["clear_first"][..]), (3, &[][..])] {
                let r = send("글", flags);
                assert_eq!((&r["result"]["held"], &r["result"]["hold_seq"]), (&json!(true), &json!(seq)), "{flags:?}: {r}");
            }
            rpc(&daemon, "update.release", &json!({"txn": t})).unwrap();
            tick(&daemon);
            assert!(!s.pending_queue.lock().unwrap().iter().any(|e| e.text.contains("/clear")), "늦은 /clear 가 큐에 들어갔다");
            drop(g);
        });
        *QUIESCE.lock().unwrap() = None;
    }

    /// ★1.1.22 R3-4: 임대 갱신 = 만료 전·같은 세대만 · 만료(스스로 해제)·세대 다름·정비 모드 없음(데몬 재시작) = quiesce_lost · 갱신하면 기한이 다시 잡힘.
    #[test]
    fn quiesce_renew_only_while_held_same_gen_1122() {
        with_dir("renew", |dir| {
            let sock = dir.join("d");
            std::fs::create_dir_all(&sock).unwrap();
            let daemon = Daemon::new(sock.join("cysd.sock"));
            let g = cys::update::lock::acquire(dir, "runner").unwrap();
            let t = g.token().render();
            assert_eq!(rpc(&daemon, "update.quiesce", &json!({"txn": t, "renew_gen": 1})).unwrap_err().0, "quiesce_lost", "정비 모드 없음(데몬 재시작 꼴)");
            let gen = rpc(&daemon, "update.quiesce", &json!({"txn": t, "ttl_secs": 60})).unwrap()["gen"].as_u64().unwrap();
            assert_eq!(rpc(&daemon, "update.quiesce", &json!({"txn": t, "renew_gen": gen + 1})).unwrap_err().0, "quiesce_lost", "세대 다름");
            // ★830 m3(변이 N8): `renew_gen` 키가 있으면 값이 정수가 아니어도(null·문자열) 갱신 분기 = bad_params — 옛 분기(새 정비 세션)로
            //   새지 않는다(세대·세션 파일 그대로). v1.1.21 은 이 키를 무시하고 새 세션을 열었다 = 키를 싣는 클라이언트 = 1.1.22 러너 하나.
            for bad in [Value::Null, json!("1"), json!(-1), json!(1.5)] {
                let before = (QUIESCE.lock().unwrap().as_ref().map(|q| q.gen), std::fs::read(dir.join(quiesce::SESSION_FILE)).ok());
                assert_eq!(rpc(&daemon, "update.quiesce", &json!({"txn": t, "renew_gen": bad})).unwrap_err().0, "bad_params", "renew_gen={bad}");
                let after = (QUIESCE.lock().unwrap().as_ref().map(|q| q.gen), std::fs::read(dir.join(quiesce::SESSION_FILE)).ok());
                assert_eq!(before, after, "renew_gen={bad}: 새 정비 세션을 열면 안 됨");
            }
            QUIESCE.lock().unwrap().as_mut().unwrap().until = Instant::now() + Duration::from_secs(5);
            assert_eq!(rpc(&daemon, "update.quiesce", &json!({"txn": t, "renew_gen": gen, "ttl_secs": 600})).unwrap()["renewed"], true);
            let left = QUIESCE.lock().unwrap().as_ref().unwrap().until.saturating_duration_since(Instant::now());
            assert!(left > Duration::from_secs(500), "기한이 다시 잡힘: {left:?}");
            // 만료 = 스스로 해제(틱이 다시 쏠 수 있었던 순간) → 이어 붙이지 않음.
            QUIESCE.lock().unwrap().as_mut().unwrap().until = Instant::now() - Duration::from_secs(1);
            assert!(!quiesced(), "만료 = 해제");
            assert_eq!(rpc(&daemon, "update.quiesce", &json!({"txn": t, "renew_gen": gen})).unwrap_err().0, "quiesce_lost", "만료 뒤 갱신 거부");
            drop(g);
            let _ = daemon;
        });
        *QUIESCE.lock().unwrap() = None;
    }

    /// ★2판 C2: 러너(세대 1)가 정비 세션을 연 채 죽음 → 복구기가 새 잠금(세대 2)을 잡고 그 토큰으로 `update.release` = 세션이 풀린다
    /// (최대 TTL 까지 남지 않음) · 세션 파일도 새 세대. 옛 토큰은 소유자가 아니라 거부.
    #[test]
    fn recovery_generation_adopts_and_releases_dead_runner_session() {
        with_dir("adopt", |dir| {
            let sock = dir.join("d");
            std::fs::create_dir_all(&sock).unwrap();
            let daemon = Daemon::new(sock.join("cysd.sock"));
            let g1 = cys::update::lock::acquire(dir, "runner").unwrap();
            let t1 = g1.token().render();
            rpc(&daemon, "update.quiesce", &json!({"txn": t1, "ttl_secs": 600})).unwrap();
            assert!(quiesced());
            drop(g1); // 러너 죽음
            let g2 = cys::update::lock::acquire(dir, "recover").unwrap();
            let t2 = g2.token();
            assert_eq!(rpc(&daemon, "update.release", &json!({"txn": t1})).unwrap_err().0, "txn_busy", "옛 세대 거부");
            assert_eq!(rpc(&daemon, "update.release", &json!({"txn": t2.render()})).unwrap()["released"], true);
            assert!(!quiesced());
            let sess: quiesce::Session = quiesce::read_json(dir, quiesce::SESSION_FILE).unwrap();
            assert_eq!(sess.txn_id, t2.txn_id);
            drop(g2);
            let _ = daemon;
        });
        *QUIESCE.lock().unwrap() = None;
    }
}
