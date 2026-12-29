//! 정비 모드 — 세대 토큰 · S5 재검사 · 보류 재생 원장(설계 AUTO-UPDATE-118 §3-3 · 1R BLOCK 5 · 2R 신규 BLOCK 6 · 3R 신규 BLOCK 1).
//! 데몬 쪽 RPC(`update.quiesce`·`update.release`·`update.seat_token`)와 배달 훅은 cysd `update_hold` 가 이 순수 함수·파일 계약을 쓴다.
//!
//! ★재생 원자성(설계와 다른 꼴 · 같은 보장 — HANDOFF-U2 §2): 설계는 `queue-state.json` 머리 칸 `hold_ingested` 를 큐와 같은 rename 에
//! 싣자고 했으나, 그 파일은 **JSON 배열**이고 옛 데몬(롤백 대상)이 배열로 읽는다(형식 변경 = 롤백 판독 불능). 그래서:
//! - ① 로그 → 큐(정확히 한 번): 큐 항목 id = `hold:<txn>:<seq>` · 넣기 전에 **이미 큐에 있는 id** 와 **재생 원장에 있는 id** 를 뺀다.
//!   재생 원장(`hold-delivery.jsonl` · append + fsync)은 주입 **전에** `delivering` 을 적으므로, 큐에서 사라진 항목(배달됨)도 원장에
//!   남는다 → 「큐 쓰기와 upto 기록 사이에 죽음」·「배달 뒤 upto 미기록」 어느 쪽이든 다시 넣는 일 0. `hold-ingested.json`(upto)은
//!   읽기 범위를 줄이는 최적화일 뿐 정확성 근거가 아니다.
//! - ② 큐 → 좌석(최대 한 번): 주입 직전 원장 `delivering` → 주입 → `delivered`(인계 실패 = `aborted` · 다음 틱 재시도 허용).
//!   재기동 뒤 `delivering` 만 남은 id = 자동 재주입 0 · 보낸 쪽에 「배달 확인 필요」 1건.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::Path;

pub const LEDGER_FILE: &str = "hold-delivery.jsonl";
/// 보류 로그 쪽 커서 `{delivered_hold_seq}` — 큐 커밋을 **다시 읽어 확인한 뒤에만** 전진(설계 §3-3 ① · `--check` N3 이 같은 파일을 읽는다).
pub const INGESTED_FILE: &str = "hold-cursor.json";

pub fn read_cursor(dir: &Path) -> Option<u64> {
    read_json::<serde_json::Value>(dir, INGESTED_FILE).and_then(|v| v.get("delivered_hold_seq").and_then(|x| x.as_u64()))
}

pub fn write_cursor(dir: &Path, n: u64) -> Result<(), String> {
    write_json(dir, INGESTED_FILE, &serde_json::json!({"delivered_hold_seq": n}))
}
pub const SESSION_FILE: &str = "hold-session.json";
/// 기본 TTL(설계 `ttl_secs: 900`).
pub const DEFAULT_TTL_SECS: u64 = 900;
pub const ORIGIN: &str = "update_hold";
/// S3 기준 토큰이 저장의 꼬리 출력을 기다리는 상한(초).
pub const TAIL_CAP_SECS: u64 = 120;

/// 좌석 하나의 관측(세대 토큰 칸).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatTok {
    pub surface_id: u64,
    pub role: Option<String>,
    pub output_gen: u64,
    /// 마지막 사람 입력의 데몬 단조 시각(ms · 데몬 시작 기준) — None = 사람 입력 없음.
    pub human_input_mono_ms: Option<u64>,
    pub pending_input_bytes: u64,
    pub queue_len: u64,
    /// 자기신고 working 이면 true · 판정 불가 = None.
    pub working: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub txn_id: String,
    pub gen: u64,
    pub hold_seq: u64,
    pub seats: Vec<SeatTok>,
}

/// S5 재검사(순수): `t1` = drain 뒤 찍은 토큰 · `t2` = 정착 창 뒤 다시 찍은 토큰. 사유가 하나라도 있으면 보류(unknown = 보류 · fail-closed).
pub fn recheck_diff(t1: &Token, t2: &Token) -> Vec<String> {
    let mut why = Vec::new();
    if t1.txn_id != t2.txn_id || t1.gen != t2.gen {
        why.push("정비 모드 세대 바뀜".to_string());
    }
    let a: BTreeMap<u64, &SeatTok> = t1.seats.iter().map(|s| (s.surface_id, s)).collect();
    let b: BTreeMap<u64, &SeatTok> = t2.seats.iter().map(|s| (s.surface_id, s)).collect();
    if a.keys().ne(b.keys()) {
        why.push("좌석 집합 바뀜".to_string());
    }
    for (id, x) in &a {
        let Some(y) = b.get(id) else { continue };
        if y.human_input_mono_ms != x.human_input_mono_ms {
            why.push(format!("좌석 {id} 사람 입력"));
        }
        if y.output_gen != x.output_gen && !super::mutant("U2-S5OUT") {
            why.push(format!("좌석 {id} 새 출력"));
        }
        if y.queue_len > x.queue_len {
            why.push(format!("좌석 {id} 큐 증가"));
        }
        if y.pending_input_bytes > 0 {
            why.push(format!("좌석 {id} 미제출 입력"));
        }
        match y.working {
            Some(false) => {}
            Some(true) => why.push(format!("좌석 {id} working")),
            None => why.push(format!("좌석 {id} 판정 불가")),
        }
    }
    if t2.hold_seq > t1.hold_seq {
        why.push("보류 로그 증가".to_string());
    }
    why
}

/// S3 기준 토큰 정착(순수): 앞뒤 관측에서 좌석 집합·출력 세대가 그대로이고 working 자기신고가 없는가 — S4 저장의 꼬리 출력이 끝났는가.
pub fn output_settled(a: &Token, b: &Token) -> bool {
    let quiet = |x: &Token, y: &Token| x.seats.len() == y.seats.len() && x.seats.iter().zip(&y.seats).all(|(p, q)| p.surface_id == q.surface_id && p.output_gen == q.output_gen);
    quiet(a, b) && b.seats.iter().all(|s| s.working != Some(true))
}

/// `now` 에 있고 `before` 에 없는 좌석(순수) — 저장 지시를 받지 못한 좌석.
pub fn new_seats(before: &Token, now: &Token) -> Vec<u64> {
    now.seats.iter().map(|s| s.surface_id).filter(|id| !before.seats.iter().any(|b| b.surface_id == *id)).collect()
}

/// 기준 토큰의 출력 세대만 `now` 로 옮긴다(순수 · 설계 §3-3 「drain 이 쓴 출력은 제외」) — 사람 입력·큐·미제출·보류 seq 칸은 정비 모드에 든
/// 시점 값을 지켜, 정착을 기다린 동안의 입력도 S5 가 잡는다. 없어진 좌석은 그대로 두어 「좌석 집합 바뀜」 으로 남긴다.
pub fn rebase_output(base: &mut Token, now: &Token) {
    for s in &mut base.seats {
        if let Some(n) = now.seats.iter().find(|n| n.surface_id == s.surface_id) {
            s.output_gen = n.output_gen;
        }
    }
}

/// 데몬이 RPC 토큰을 받아들이는 조건: 소유자 기록 `txn_id`·`epoch` 일치 · 묘비 아님 · 잠금이 실제로 잡혀 있음.
pub fn verify_owner_token(dir: &Path, token: &str) -> Result<super::lock::Token, String> {
    let t = super::lock::Token::parse(token).ok_or("토큰 형식")?;
    let o = super::lock::read_owner(dir).ok_or("소유자 기록 없음")?;
    if o.txn_id != t.txn_id || o.epoch != t.epoch || o.released {
        return Err("토큰 불일치·해제됨".into());
    }
    if super::lock::is_held(dir) != Some(true) && !super::mutant("U2-TOK") {
        return Err("잠금 없음".into());
    }
    Ok(t)
}

// ── 재생 원장 ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    Ingested,
    Delivering,
    Delivered,
    Aborted,
    /// 재기동 뒤 `delivering` 만 남음 → 재주입 0 · 보낸 쪽 통지 끝.
    Unconfirmed,
    /// 대상 좌석 없음 등 — 배달하지 않고 통지.
    Undeliverable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerRow {
    pub id: String,
    pub mark: Mark,
    pub at: i64,
}

/// 원장 1줄 append + fsync(주입 전 `delivering` 은 이 함수가 Ok 를 돌려준 뒤에만 주입한다).
pub fn ledger_append(dir: &Path, id: &str, mark: Mark) -> Result<(), String> {
    super::ensure_private_dir(dir)?;
    let row = LedgerRow { id: id.to_string(), mark, at: super::clock::now_stamp().wall };
    let mut line = serde_json::to_vec(&row).map_err(|e| e.to_string())?;
    line.push(b'\n');
    let mut o = std::fs::OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let path = dir.join(LEDGER_FILE);
    // ★1.1.29: 쓰다 끊긴 꼬리(Ok 를 돌려준 적 없는 표지)를 잘라낸다 — 이어붙으면 온전한 줄 하나가 깨져 원장 전체가 판독 불가가 되고 재생이 영영 선다.
    // 자르는 손잡이는 따로 연다: 윈도우에서 덧붙이기로 연 파일은 길이를 바꿀 수 없다.
    let buf = match std::fs::read(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()), // 꼬리를 못 봤으면 이어 적지 않는다
        r => r.unwrap_or_default(),
    };
    if buf.last().is_some_and(|&b| b != b'\n') {
        let keep = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i as u64 + 1);
        std::fs::OpenOptions::new().write(true).open(&path).and_then(|f| f.set_len(keep)).map_err(|e| format!("꼬리 자르기: {e}"))?;
    }
    let mut f = o.open(&path).map_err(|e| e.to_string())?;
    f.write_all(&line).map_err(|e| e.to_string())?;
    f.sync_data().map_err(|e| format!("fsync: {e}"))
}

/// 원장을 읽은 것.
#[derive(Debug, Default)]
pub struct Ledger {
    /// id → 마지막 표지.
    pub last: HashMap<String, Mark>,
    /// `ingested`(큐 파일에 선 것을 확인함)가 한 번이라도 적힌 id.
    pub ingested: std::collections::HashSet<String>,
}

impl Ledger {
    /// 재생이 더 할 일이 없는가. 마지막이 `aborted` 인데 `ingested` 가 없으면 = 큐 파일에 선 적 없이 배달이 취소된 글(한 글자도 안 씀) → 아직 할 일이 있다.
    pub fn settled(&self, id: &str) -> bool {
        self.last.get(id).is_some_and(|m| *m != Mark::Aborted || self.ingested.contains(id))
    }
    /// 다시 넣을 일이 **영영** 없는가 — `delivering` 은 쓰기 전에 취소되면 `aborted` 로 되돌아올 수 있어, 큐 파일에 선 적이 없으면 아직 끝이 아니다.
    pub fn closed(&self, id: &str) -> bool {
        self.ingested.contains(id) || matches!(self.last.get(id), Some(Mark::Delivered | Mark::Unconfirmed | Mark::Undeliverable))
    }
    pub fn note(&mut self, id: &str, mark: Mark) {
        if mark == Mark::Ingested {
            self.ingested.insert(id.to_string());
        }
        self.last.insert(id.to_string(), mark);
    }
}

/// id → 마지막 표지.
pub fn ledger_marks(dir: &Path) -> Result<HashMap<String, Mark>, String> {
    ledger_read(dir).map(|l| l.last)
}

/// 개행 없는 꼬리(쓰다 끊김)는 무시한다(그 표지는 Ok 를 돌려준 적이 없다).
pub fn ledger_read(dir: &Path) -> Result<Ledger, String> {
    let buf = match std::fs::read(dir.join(LEDGER_FILE)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Ledger::default()),
        Err(e) => return Err(e.to_string()),
    };
    let keep = buf.iter().rposition(|&b| b == b'\n').map(|i| i + 1).unwrap_or(0);
    let mut m = Ledger::default();
    for line in buf[..keep].split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
        let r: LedgerRow = serde_json::from_slice(line).map_err(|e| format!("재생 원장 손상: {e}"))?;
        m.note(&r.id, r.mark);
    }
    Ok(m)
}

/// 주입 직전 판정(순수): 원장 표지가 없거나 `ingested`·`aborted` 면 주입 가능 · `delivering`·`delivered`·`unconfirmed`·`undeliverable`
/// = 주입 금지(큐에서 빼고 필요하면 통지).
pub fn may_inject(mark: Option<Mark>) -> bool {
    matches!(mark, None | Some(Mark::Ingested) | Some(Mark::Aborted)) || super::mutant("U2-ATMOST")
}

/// 재생 ① 판정(순수): 큐에 없고 원장에서 끝나지 않은 줄만 넣는다(정확히 한 번).
pub fn needs_ingest(id: &str, in_queue: &std::collections::HashSet<String>, ledger: &Ledger) -> bool {
    !in_queue.contains(id) && (super::mutant("U2-REPLAY") || !ledger.settled(id))
}

/// 갱신이 끝나기를 기다렸다 재생할 것인가(순수). 갱신 도중에 큐에 넣은 글은 되돌리기가 큐 파일(`queue-state.json` = 스냅샷 안)을 정비 앞의 것으로 돌릴 때
/// 사라지는데, 장부와 커서(스냅샷 밖)는 「넣었다」 로 남는다.
/// - `can_roll_back` = 끝나지 않은 갱신 기록이 남아 있다(러너가 죽었어도 복구기가 되돌릴 수 있다).
/// - `held` = 갱신 잠금이 잡혀 있음 · `seen_here` = 이 데몬이 정비를 직접 걸었거나 해제를 받음(그 잠금은 곧 풀린다).
/// 시간으로 풀지 않는다 — 풀면 그 뒤의 되돌리기에 소리 없이 사라진다. 끝내 안 끝나면 글이 만료 시간을 넘겨 「못 전함」 으로 알려진다.
pub fn waits_for_txn(can_roll_back: bool, held: bool, seen_here: bool) -> bool {
    can_roll_back || (held && !seen_here)
}

/// 정비 세션 기록(보류 로그 줄이 어느 트랜잭션 것인지 — 큐 id 의 `txn` 칸).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub txn_id: String,
    pub gen: u64,
    /// 이 세션이 시작될 때의 보류 로그 마지막 seq(이 세션의 줄 = 그보다 큰 것).
    pub from_hold_seq: u64,
    /// ★1.1.29: 이 세션보다 앞선 정비에서 **1.1.28 이하가 적은**(정비 번호 칸이 없는) 줄이 아직 안 갔으면 그 정비. 새 판이 적은 줄은 제 번호를 갖는다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy: Option<LegacySpan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacySpan {
    pub txn_id: String,
    pub from_hold_seq: u64,
}

impl Session {
    /// 정비 번호 칸이 없는 줄이 어느 정비의 것인가(None = 이어받지 못한 더 옛 정비 — 옛 판이 이미 버린 줄).
    pub fn legacy_txn(&self, hold_seq: u64) -> Option<&str> {
        if hold_seq > self.from_hold_seq {
            return Some(&self.txn_id);
        }
        self.legacy.as_ref().filter(|l| hold_seq > l.from_hold_seq).map(|l| l.txn_id.as_str())
    }

    /// 새 정비가 이 세션을 덮어쓸 때 넘겨줄 것 — 아직 안 간(`cursor` 뒤) 번호 없는 줄이 있을 때만.
    pub fn carry(self, cursor: u64, records: &[super::hold::HoldRecord]) -> Option<LegacySpan> {
        let span = self.legacy.unwrap_or(LegacySpan { txn_id: self.txn_id, from_hold_seq: self.from_hold_seq });
        records.iter().any(|r| r.txn.is_none() && r.hold_seq > cursor.max(span.from_hold_seq)).then_some(span)
    }
}

pub fn write_json(dir: &Path, name: &str, v: &impl Serialize) -> Result<(), String> {
    super::ensure_private_dir(dir)?;
    let b = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    super::journal::durable_write(&dir.join(name), &b)
}

pub fn read_json<T: for<'de> Deserialize<'de>>(dir: &Path, name: &str) -> Option<T> {
    serde_json::from_slice(&std::fs::read(dir.join(name)).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::hold::{queue_item_id, HoldLog};
    use std::collections::HashSet;

    /// `upto` 뒤의 줄 가운데 넣을 것의 id.
    fn plan(txn: &str, recs: &[crate::update::hold::HoldRecord], upto: u64, queue: &HashSet<String>, marks: &Ledger) -> Vec<String> {
        recs.iter().filter(|r| r.hold_seq > upto).map(|r| queue_item_id(txn, r.hold_seq)).filter(|id| needs_ingest(id, queue, marks)).collect()
    }
    fn seat(id: u64) -> SeatTok {
        SeatTok { surface_id: id, role: Some(format!("w{id}")), output_gen: 10, human_input_mono_ms: Some(5), pending_input_bytes: 0, queue_len: 0, working: Some(false) }
    }
    fn tok(seats: Vec<SeatTok>) -> Token {
        Token { txn_id: "t".into(), gen: 1, hold_seq: 0, seats }
    }

    /// §7-1 「정비 모드: 토큰 뒤 사람 입력·새 출력·큐 → S5 보류」 + unknown = 보류.
    #[test]
    fn s5_recheck_flags_each_change_and_unknown() {
        let t1 = tok(vec![seat(1), seat(2)]);
        assert!(recheck_diff(&t1, &t1.clone()).is_empty());
        let cases: Vec<(&str, Box<dyn Fn(&mut Token)>)> = vec![
            ("사람 입력", Box::new(|t: &mut Token| t.seats[0].human_input_mono_ms = Some(99))),
            ("새 출력", Box::new(|t: &mut Token| t.seats[0].output_gen = 11)),
            ("큐 증가", Box::new(|t: &mut Token| t.seats[1].queue_len = 1)),
            ("미제출", Box::new(|t: &mut Token| t.seats[1].pending_input_bytes = 3)),
            ("working", Box::new(|t: &mut Token| t.seats[1].working = Some(true))),
            ("판정 불가", Box::new(|t: &mut Token| t.seats[1].working = None)),
            ("좌석 집합", Box::new(|t: &mut Token| t.seats.push(seat(3)))),
            ("세대", Box::new(|t: &mut Token| t.gen = 2)),
            ("보류 로그", Box::new(|t: &mut Token| t.hold_seq = 1)),
        ];
        for (want, f) in cases {
            let mut t2 = t1.clone();
            f(&mut t2);
            let w = recheck_diff(&t1, &t2);
            assert!(w.iter().any(|x| x.contains(want)), "{want}: {w:?}");
        }
    }

    /// ★1.1.11: 꼬리 출력을 기다린 동안의 사람 입력·큐는 기준에서 지워지지 않는다(출력 세대만 옮긴다) · working·출력 변화 = 미정착.
    #[test]
    fn settling_rebases_output_only_and_keeps_input_evidence() {
        let first = tok(vec![seat(1), seat(2)]);
        let mut later = first.clone();
        later.seats[0].output_gen = 50;
        later.seats[1].human_input_mono_ms = Some(99);
        later.seats[1].queue_len = 2;
        assert!(!output_settled(&first, &later), "출력 변화 = 미정착");
        let mut still = later.clone();
        assert!(output_settled(&later, &still));
        still.seats[0].working = Some(true);
        assert!(!output_settled(&later, &still), "working = 미정착");
        let mut base = first.clone();
        rebase_output(&mut base, &later);
        assert_eq!(base.seats[0].output_gen, 50);
        let w = recheck_diff(&base, &later);
        assert!(!w.iter().any(|x| x.contains("새 출력")), "{w:?}");
        assert!(w.iter().any(|x| x.contains("사람 입력")) && w.iter().any(|x| x.contains("큐 증가")), "입력 증거 유지: {w:?}");
        assert!(new_seats(&later, &first).is_empty());
        let mut grown = first.clone();
        grown.seats.push(seat(3));
        assert_eq!(new_seats(&first, &grown), vec![3], "저장 뒤 새 좌석");
        let mut gone = later.clone();
        gone.seats.pop();
        assert!(!output_settled(&later, &gone), "좌석 집합 변화 = 미정착");
        rebase_output(&mut base, &gone);
        assert!(recheck_diff(&base, &gone).iter().any(|x| x.contains("좌석 집합")));
    }

    /// ★B8 crash 행렬(U1 이관): 보류 로그(ACK 뒤 내구) → 재생 ① 의 각 지점에서 죽어도 같은 줄이 두 번 큐에 들어가지 않고 사라지지도
    /// 않는다. 지점 = ⓐ 큐 쓰기 전 ⓑ 큐 쓰기 뒤·upto 전 ⓒ 주입 직전 `delivering` 뒤 ⓓ 주입 뒤·`delivered` 전 ⓔ 정상.
    #[test]
    fn b8_crash_matrix_replay_exactly_once_and_inject_at_most_once() {
        let base = std::env::temp_dir().join(format!("cys-u2-b8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for point in ["a", "b", "c", "d", "e", "f"] {
            let d = base.join(point);
            let mut h = HoldLog::open(&d).unwrap();
            for i in 0..3 {
                let ack = h.append("w1", "send", &format!("m{i}"), 1).unwrap();
                // ACK 재독: ACK 받은 줄은 다시 열어도 있다
                assert_eq!(HoldLog::open(&d).unwrap().records_after(ack.hold_seq - 1).unwrap()[0].hold_seq, ack.hold_seq);
            }
            let recs = h.records_after(0).unwrap();
            let txn = "0123456789abcdef0123456789abcdef";
            // 「데몬」 = 큐(id 집합) + 주입 기록. 1회차.
            let mut queue: HashSet<String> = HashSet::new();
            let mut injected: Vec<String> = Vec::new();
            let marks = ledger_read(&d).unwrap();
            let plan = plan(txn, &recs, 0, &queue, &marks);
            assert_eq!(plan.len(), 3);
            if point != "a" {
                queue.extend(plan.iter().cloned()); // 큐 원자 쓰기 성공
            }
            if point == "e" || point == "c" || point == "d" {
                write_cursor(&d, 3).unwrap();
            }
            // 첫 항목 주입 시도
            let first = plan[0].clone();
            if matches!(point, "c" | "d" | "e" | "f") {
                assert!(may_inject(ledger_marks(&d).unwrap().get(&first).copied()));
                ledger_append(&d, &first, Mark::Delivering).unwrap();
                if point != "c" {
                    injected.push(first.clone());
                }
                if point == "e" || point == "f" {
                    ledger_append(&d, &first, Mark::Delivered).unwrap();
                    queue.remove(&first);
                }
            }
            if point == "f" {
                // ⓕ 큐 쓰기 → 첫 항목 배달·큐에서 빠짐 → 커서 기록 **전에** 죽음(upto 0 그대로)
                let _ = std::fs::remove_file(d.join(INGESTED_FILE));
            }
            // ── 죽음 → 재기동: 큐 파일(queue)은 남고, 원장·로그는 디스크에서 다시 읽는다 ──
            let marks = ledger_read(&d).unwrap();
            let upto: u64 = read_cursor(&d).unwrap_or(0);
            let again = self::plan(txn, &recs, upto, &queue, &marks);
            if point == "f" {
                assert!(!again.contains(&first), "f: 배달돼 큐에서 빠진 항목을 다시 넣지 않는다(재생 원장)");
            }
            queue.extend(again.iter().cloned());
            // 정확히 한 번: 3줄 전부가 「큐에 있음 ∪ 원장 표지」 에 정확히 한 번
            for r in &recs {
                let id = queue_item_id(txn, r.hold_seq);
                let present = queue.contains(&id) || marks.last.contains_key(&id);
                assert!(present, "{point}: {id} 사라짐");
            }
            // 재기동 뒤 주입 판정: delivering 만 남은 항목은 재주입 0(최대 한 번)
            for id in queue.clone() {
                if may_inject(marks.last.get(&id).copied()) {
                    injected.push(id.clone());
                }
            }
            let mut seen = HashSet::new();
            for i in &injected {
                assert!(seen.insert(i.clone()), "{point}: {i} 두 번 주입");
            }
            if point == "a" || point == "b" {
                assert_eq!(injected.len(), 3, "{point}: 전부 한 번씩");
            }
            if point == "c" {
                assert_eq!(injected.len(), 2, "c: delivering 만 남은 1건은 재주입 안 함(통지 대상)");
            }
        }
    }

    /// 큐 파일에 선 적 없이 배달이 취소된 글만 다시 할 일이다 — 선 적이 있으면 그 뒤에 큐가 비운 것(사용자 비우기 · 만료)을 되살리지 않는다.
    #[test]
    fn an_aborted_text_is_open_only_if_it_never_reached_the_queue_file() {
        let mut l = Ledger::default();
        assert!(!l.settled("a"));
        for m in [Mark::Delivering, Mark::Delivered, Mark::Unconfirmed, Mark::Undeliverable, Mark::Ingested] {
            l.note("a", m);
            assert!(l.settled("a"), "{m:?}");
        }
        l.note("b", Mark::Delivering);
        assert!(l.settled("b") && !l.closed("b") && l.closed("a"), "쓰는 중 = 지금은 안 넣지만 취소되면 되돌아온다");
        l.note("a", Mark::Aborted);
        l.note("b", Mark::Aborted);
        assert!(l.settled("a") && !l.settled("b"));
    }

    #[test]
    fn replay_waits_while_the_update_can_still_roll_back() {
        assert!(waits_for_txn(false, true, false));
        assert!(!waits_for_txn(false, false, false), "잠금도 기록도 없음 = 갱신 없음");
        assert!(!waits_for_txn(false, true, true), "해제를 받았거나 정비를 직접 건 데몬");
        assert!(waits_for_txn(true, false, true), "러너가 죽어 잠금이 풀렸어도 복구기가 되돌릴 수 있다");
    }

    #[test]
    fn owner_token_must_match_and_lock_must_be_held() {
        let d = std::env::temp_dir().join(format!("cys-u2-qtok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let g = crate::update::lock::acquire(&d, "runner").unwrap();
        let t = g.token().render();
        assert!(verify_owner_token(&d, &t).is_ok());
        let mut bad = crate::update::lock::Token::parse(&t).unwrap();
        bad.epoch += 1;
        assert!(verify_owner_token(&d, &bad.render()).is_err());
        let owner = std::fs::read(d.join(crate::update::lock::OWNER_FILE)).unwrap();
        drop(g);
        assert!(verify_owner_token(&d, &t).is_err(), "해제 뒤 = 거부");
        // 죽은 소유자(묘비를 못 쓰고 죽음 · OS 가 잠금만 풂): 소유자 기록은 그대로 맞지만 잠금이 없다 → 거부(잠금 실재 검사)
        std::fs::write(d.join(crate::update::lock::OWNER_FILE), &owner).unwrap();
        assert!(verify_owner_token(&d, &t).is_err(), "잠금 없는 옛 소유자 토큰 = 거부");
    }

    #[test]
    fn ledger_ignores_torn_tail() {
        let d = std::env::temp_dir().join(format!("cys-u2-ledger-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        ledger_append(&d, "hold:x:1", Mark::Delivering).unwrap();
        let mut f = std::fs::OpenOptions::new().append(true).open(d.join(LEDGER_FILE)).unwrap();
        f.write_all(br#"{"id":"hold:x:1","mark":"deliv"#).unwrap();
        assert_eq!(ledger_marks(&d).unwrap().get("hold:x:1"), Some(&Mark::Delivering));
        ledger_append(&d, "hold:x:2", Mark::Delivered).unwrap();
        let m = ledger_marks(&d).expect("끊긴 꼬리에 이어붙어 원장이 깨졌다");
        assert_eq!((m.len(), m.get("hold:x:1"), m.get("hold:x:2")), (2, Some(&Mark::Delivering), Some(&Mark::Delivered)));
        assert!(!may_inject(Some(Mark::Delivering)) && may_inject(Some(Mark::Aborted)) && may_inject(None));
    }
}
