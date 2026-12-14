//! 독립 검증(V · TICKET=cysr-1123-autoupdate-verify-1214) — 1.1.23 묶음 4(④③⑥) 고침 7커밋(머리 d4790e18c)을 만든 좌석의 시험
//! (`realops_1123_tests.rs`)이 안 덮는 곳에서 가른다. **기록만 한다 — 제품 코드는 고치지 않는다.**
//! 이름 규칙: `v_…` = 확인(녹) · `f<번호>…` = 결함 재현(적색인 채 커밋 · 번호 = 작업 폴더 FINDINGS.md).
//! ★발행 가지 반입(만든 좌석 A · master#3dbd8a01 ①): verify 가지 501a43dec 의 이 파일에서 ⑥-a 시험(f1·f1b·f2·f5·v_rename_rolled_back_edges ·
//! v_rb_swap_passes_from_then_to + 그 도우미)만 뺐다(⑥-a = 되돌림 · 1.1.24 재설계 명세 = 그 시험 원문) · f3 = #[ignore](단언 무수정 · 사유 = 속성) · 그 밖 글자 그대로.
//! ★넷째 고침(master#2cafae78 Q7 다): 자식 글·자유 사유를 담는다고 단언하는 v_human_wait_through_record_real_key_backoff_and_no_side_channels ·
//! v_fail_detail_char_boundaries_and_json_safety 와 ⑥-c 단언 v_child_spawn_failure_unchanged_and_unlogged · v_child_log_rc0_stderr_perms_and_header_fields ·
//! v_child_log_cap_boundaries · v_pack_only_path_gets_detail_and_child_log_with_flag_off 도 뺐다(원문 = 501a43dec · 1.1.24 명세).
//! 실행: `cargo test --lib update::realops::verify_1123`

use super::*;
use crate::update::check;
use crate::update::failures::{self, Class};
use crate::update::journal::{self, Journal, State};
use crate::update::mac;
use crate::update::notify::{self, Outcome as NOutcome};
use crate::update::runner::{Outcome, Runner};
use serde_json::Map;

const TXN_A: &str = "fedcba9876543210fedcba9876543210";
const TXN_B: &str = "0123456789abcdef0123456789abcdef";

fn target() -> &'static str {
    crate::update::buildinfo::TARGET
}

fn state_of(upd: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(upd.join(notify::STATE_FILE)).unwrap()).unwrap()
}

fn key(seq: u64) -> String {
    check::failure_key("cysr", "stable", target(), seq)
}

/// check.rs N8 술어 그대로(영구 ∨ 다음 시도 시각 전).
fn n8_blocks(upd: &Path, seq: u64, now: i64) -> bool {
    check::read_state(upd).unwrap().failures.get(&key(seq)).map(|f| f.class == "permanent" || f.next_at > now).unwrap_or(false)
}

fn nout(kind: &'static str, code: ErrCode, seq: u64) -> NOutcome {
    NOutcome {
        kind,
        code,
        component: "cysr".into(),
        channel: "stable".into(),
        target: "t".into(),
        release_seq: seq,
        from_release_seq: 8,
        from_version: "1.1.22".into(),
        to_version: "1.1.23".into(),
        force_permanent: false,
        detail: String::new(),
        fail_detail: String::new(),
        notes_ko: None,
    }
}

// ───────────────────────────── ④ 실패 기록 키 · stage 정리 ─────────────────────────────

/// ④ 본체 판 규칙(사적 함수 직접): 저널 0 + S2 미진입 = 0 · 저널 0 + S2 진입 = 자산 seq · 저널 값이 있으면 **늘 저널**(S2 seq 와 달라도).
#[cfg(unix)]
#[test]
fn v_body_seq_rules_1123() {
    let (d, _upd, _root, mut ops) = super::tests::recon_rig("v23-bodyseq");
    let mut j = Journal::new(TXN_A, 2);
    assert_eq!((j.release_seq, ops.s2_seq), (0, None));
    assert_eq!(ops.body_seq(&j), 0, "S2 미진입 = 종전 0");
    ops.s2_seq = Some(9);
    assert_eq!(ops.body_seq(&j), 9, "저널 0 + S2 진입 = 자산 seq");
    j.release_seq = 5;
    assert_eq!(ops.body_seq(&j), 5, "저널 값이 있으면 저널(후보 seq 와 달라도)");
    ops.s2_seq = Some(0);
    j.release_seq = 0;
    assert_eq!(ops.body_seq(&j), 0);
    let _ = std::fs::remove_dir_all(&d);
}

/// ④ 미룸 정리가 **그 seq 의 stage 만** 지운다 — 다른 seq 의 `.cysr.app.new-<n>`(7·10)은 그대로 · 같은 seq 두 번 실패 = count 2 ·
/// `…/0` 키는 끝까지 없음.
#[cfg(unix)]
#[test]
fn v_s2_fail_clears_only_its_own_stage_and_counts_up_1123() {
    let (d, upd, _root, mut ops) = super::tests::recon_rig("v23-s2other");
    ops.cand.asset.target = target().into();
    let (s9, s7, s10) = (mac::staged_path(&ops.env.canonical_app, 9), mac::staged_path(&ops.env.canonical_app, 7), mac::staged_path(&ops.env.canonical_app, 10));
    for s in [&s9, &s7, &s10] {
        std::fs::create_dir_all(s.join("Contents")).unwrap();
    }
    let o = Runner::new(&upd, TXN_A, 2, &mut ops).run();
    assert!(matches!(&o, Outcome::Deferred(f) if f.step == "S2" && f.code == ErrCode::UrlRefused), "{o:?}");
    assert!(!s9.exists() && s7.exists() && s10.exists(), "그 seq 의 stage 만: 9={} 7={} 10={}", s9.exists(), s7.exists(), s10.exists());
    let st = state_of(&upd);
    assert_eq!((st["failures"][&key(9)]["class"].as_str(), st["failures"][&key(9)]["count"].as_u64()), (Some("permanent"), Some(1)), "{st}");
    // 같은 seq 두 번째 실패(새 txn)
    std::fs::create_dir_all(s9.join("Contents")).unwrap();
    let o = Runner::new(&upd, TXN_B, 3, &mut ops).run();
    assert!(matches!(&o, Outcome::Deferred(f) if f.step == "S2"), "{o:?}");
    let st = state_of(&upd);
    assert_eq!(st["failures"][&key(9)]["count"].as_u64(), Some(2), "{st}");
    assert!(st["failures"].get(&key(0)).is_none() && !s9.exists() && s7.exists() && s10.exists(), "{st}");
    let _ = std::fs::remove_dir_all(&d);
}


/// F3(적색): ④ 로 실패 키가 실제 seq 가 되면서, S2 **망 미도달**(curl rc≠0·HTTP 5xx·시한 초과 = `NetErr::Unreachable`)이 종전 매핑
/// 그대로 `update.dl_size_mismatch`(영구)로 **그 릴리스를 영구 격리**한다. 1.1.22 는 같은 매핑이지만 키가 `…/0` 이라 격리가 걸리지 않았다
/// (= ④ 의 원 결함이 이 오분류를 가리고 있었다). 기대 = 망 일시 장애 1회가 그 릴리스를 영구로 막지 않는다.
#[cfg(unix)]
#[test]
#[ignore = "1.1.23 F3 고침 뒤(A · master#3dbd8a01 ②): 첫 단언이 고치기 전 매핑 문면을 핀 — 그 문면은 고침으로 사라졌고 고친 길은 realops_1123_tests::s2_net_unreachable_is_transient_with_backoff_1123 가 잰다 · 단언 무수정 · HANDOFF 반론 참고"]
fn f3_s2_network_unreachable_is_permanent_quarantine_on_real_key_1123() {
    // 매핑이 그대로인지(코드 핀): 미도달 → DlSizeMismatch
    let src = include_str!("realops.rs");
    assert!(src.contains("super::net::NetErr::Unreachable(d) => fail(ErrCode::DlSizeMismatch, \"S2\", d),"), "S2 미도달 매핑이 바뀜 — 이 시험을 다시 볼 것");
    let (d, upd, _root, mut ops) = super::tests::recon_rig("v23-f3");
    ops.cand.asset.target = target().into();
    ops.s2_seq = Some(9);
    let j = Journal::new(TXN_A, 2);
    ops.record(Some(&j), Kind::Deferred, Some(&Fail::new(ErrCode::DlSizeMismatch, "S2", "curl rc Some(28)")));
    let st = state_of(&upd);
    let e = &st["failures"][&key(9)];
    let far = crate::update::clock::wall_now() + 400 * 86400;
    assert!(
        e["class"] != "permanent" && !n8_blocks(&upd, 9, far),
        "F3: S2 망 미도달 1회 = 실제 키 영구 격리(1.1.22 는 …/0 이라 무효였음): {e}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 복구기(S2 도중 죽음 = 저널 Fetched · release_seq 0): 1.1.23 복구기는 S2 를 다시 부르지 않으므로 종전과 같다 — 실패 칸 없음 ·
/// `.cysr.app.new-9` 는 남는다(다음 틱 S2 가 서명·CDHash 재검증 뒤 다시 쓴다). 만든 좌석 📌 4번 주장의 재현.
#[cfg(unix)]
#[test]
fn v_recover_of_s2_interrupted_journal_keeps_1122_behaviour_1123() {
    let (d, upd, _root, mut ops) = super::tests::recon_rig("v23-recs2");
    ops.cand.asset.target = target().into();
    journal::advance(&upd, TXN_A, 2, State::Locked, |_| {}).unwrap();
    journal::advance(&upd, TXN_A, 2, State::Fetched, |_| {}).unwrap();
    let s9 = mac::staged_path(&ops.env.canonical_app, 9);
    std::fs::create_dir_all(s9.join("Contents")).unwrap();
    let o = Runner::new(&upd, TXN_A, 2, &mut ops).recover();
    assert!(matches!(&o, Outcome::Deferred(f) if f.step == "recover"), "{o:?}");
    assert_eq!(journal::read(&upd).journal().unwrap().state, State::Deferred);
    let st = state_of(&upd);
    assert!(st.get("failures").map_or(true, |f| f.as_object().is_some_and(|o| o.is_empty())), "{st}");
    assert!(s9.exists(), "복구기는 stage `.new-9` 를 지우지 않는다(1.1.22 와 같음)");
    let _ = std::fs::remove_dir_all(&d);
}

// ───────────────────────────── ③ 새 오류코드 · 사람 몫 ─────────────────────────────

/// v1.1.22 `failures::classify` 표(기준 트리 `src/update/failures.rs:22-36` 그대로 옮김) — None = 실패 아님.
fn classify_1122(code: ErrCode) -> Option<bool> {
    use ErrCode::*;
    match code {
        FeedSigBad | ReleaseSigBad | Revoked | UrlRefused | DlSizeMismatch | DlShaMismatch | ArchiveRefused | MacDrMismatch | MacCdhashMismatch
        | MacCodesignFail | WinA2SigBad | WinImageMismatch | BuildInfoMismatch | PackMinBinaryEmpty | WinPayloadMismatch => Some(true),
        FeedExpired | FeedReplay | ClockSuspect | DiskLow | NoRollbackAsset | TxnBusy | RotateFailed | VerifyFailed | WinLaunchBlocked
        | WinInstallerFailed | WinSacOn | WinTaskRefused | RecoverAgentMissing | MacSwapUnsupported | MacAppsNotWritable => Some(false),
        Ok | RollbackOk | RollbackFailed | RollbackBlocked | JournalCorrupt | RecoverAnomaly | InstalledRevoked => None,
        PackPlanHuman => unreachable!("1.1.22 에 없는 코드"),
    }
}

/// v1.1.22 `notify::apply`+`record_failure`(기준 트리 `src/update/notify.rs:78-131` 그대로 옮김 · stamp 없음).
fn apply_1122(m: &mut Map<String, Value>, o: &NOutcome, result_id: &str, now: i64) {
    if let Some(k) = notify::contract_kind(o.kind) {
        let mut r = json!({"result_id": result_id, "kind": k, "release_seq": o.release_seq});
        if !o.to_version.is_empty() {
            r["version"] = json!(o.to_version);
        }
        if let Some(n) = notify::clean_notes(o.notes_ko.as_deref()) {
            r["notes_ko"] = json!(n);
        }
        m.insert("last_result".into(), r);
    }
    let key = check::failure_key(&o.component, &o.channel, &o.target, o.release_seq);
    let rec = |m: &mut Map<String, Value>, deferred: bool| {
        let perm = if o.force_permanent { Some(true) } else { classify_1122(o.code) };
        let Some(perm) = perm else { return };
        if deferred && !perm {
            return;
        }
        let f = m.entry("failures").or_insert_with(|| json!({}));
        let Some(f) = f.as_object_mut() else { return };
        let count = f.get(&key).and_then(|v| v.get("count")).and_then(Value::as_u64).unwrap_or(0) as u32 + 1;
        const B: [i64; 4] = [6 * 3600, 12 * 3600, 24 * 3600, 48 * 3600];
        let (cls, next_at) = if perm { ("permanent", i64::MAX) } else { ("transient", B.get(count as usize - 1).map(|s| now + s).unwrap_or(i64::MAX)) };
        f.insert(key.clone(), json!({"class": cls, "count": count, "next_at": next_at}));
    };
    match o.kind {
        "ok" => {
            if let Some(Value::Object(f)) = m.get_mut("failures") {
                f.remove(&key);
            }
            m.remove("seats_blocked");
        }
        "deferred" => {
            m.insert("last_defer".into(), json!({"code": o.code.to_string(), "detail": o.detail, "at": now}));
            rec(m, true);
        }
        "seats_blocked" => {
            m.insert("seats_blocked".into(), json!({"reason": "journal_unrecoverable", "at": now}));
        }
        "journal_corrupt" => {
            m.remove("seats_blocked");
        }
        "installed_revoked" => {}
        _ => rec(m, false),
    }
}

/// ③⑥ 회귀 0(차등 시험): 1.1.22 에 있던 37개 코드 전부 × 결과 종류 8 × 영구 강제 2 × 앞선 실패 칸 6가지에서, 사유 칸이 빈 결과의
/// `notify::apply` 출력이 1.1.22 식과 **같은 JSON** 이다(= 새 class·detail 은 새 코드·새 칸에만 닿는다 · 깃발 꺼짐 길의
/// `installed_revoked` 기록 포함). 사유 칸이 있으면 달라지는 것은 실패 칸의 `detail` 하나뿐.
#[test]
fn v_apply_is_byte_same_as_1122_for_all_old_codes_1123() {
    let priors: [Option<Value>; 6] = [
        None,
        Some(json!({"class": "transient", "count": 1, "next_at": 5})),
        Some(json!({"class": "transient", "count": 3, "next_at": 5})),
        Some(json!({"class": "transient", "count": 4, "next_at": 5})),
        Some(json!({"class": "transient", "count": 5, "next_at": i64::MAX})),
        Some(json!({"class": "permanent", "count": 2, "next_at": i64::MAX})),
    ];
    let kinds = ["ok", "deferred", "rollback", "rollback_failed", "installed_revoked", "seats_blocked", "journal_corrupt", "pack_ok"];
    let mut n = 0;
    for code in ErrCode::ALL.into_iter().filter(|c| *c != ErrCode::PackPlanHuman) {
        for kind in kinds {
            for fp in [false, true] {
                for prior in &priors {
                    let mut o = nout(kind, code, 9);
                    o.force_permanent = fp;
                    o.detail = "사유 48자".into();
                    o.notes_ko = Some("새 판".into());
                    let mut base = Map::new();
                    base.insert("seats_blocked".into(), json!({"reason": "x"}));
                    if let Some(p) = prior {
                        base.insert("failures".into(), json!({"cysr/stable/t/9": p, "cysr/stable/t/7": {"class": "permanent", "count": 1, "next_at": i64::MAX}}));
                    }
                    let (mut a, mut b) = (base.clone(), base.clone());
                    notify::apply(&mut a, &o, "rid", 1_000_000, None);
                    apply_1122(&mut b, &o, "rid", 1_000_000);
                    assert_eq!(Value::Object(a.clone()), Value::Object(b.clone()), "{code:?} {kind} fp={fp} prior={prior:?}");
                    // 사유 칸이 있을 때: 달라지는 것 = 실패 칸 detail 뿐(칸이 새로 쓰인 경우에만)
                    o.fail_detail = "S9: 사유".into();
                    let mut c = base.clone();
                    notify::apply(&mut c, &o, "rid", 1_000_000, None);
                    if let Some(e) = c.get_mut("failures").and_then(|f| f.get_mut("cysr/stable/t/9")).and_then(Value::as_object_mut) {
                        if e.remove("detail").is_some() {
                            n += 1;
                        }
                    }
                    assert_eq!(Value::Object(c), Value::Object(b), "detail 외 차이: {code:?} {kind} fp={fp}");
                }
            }
        }
    }
    assert!(n > 0, "detail 이 한 번도 안 쓰였다 = 시험이 비었다");
    // 1.1.22 사전 37개 = 지금 사전에서 새 낱말 하나만 뺀 것(순서·낱말 전부 · 기준 트리 v1.1.22 `src/update/errors.rs:208-217` 문자열 그대로)
    let v1122 = "update.feed_sig_bad · update.feed_expired · update.feed_replay · update.release_sig_bad · \
        update.revoked · update.installed_revoked · update.url_refused · update.dl_size_mismatch · \
        update.dl_sha_mismatch · update.archive_refused · update.mac_dr_mismatch · update.mac_cdhash_mismatch · \
        update.mac_codesign_fail · update.mac_swap_unsupported · update.mac_apps_not_writable · \
        update.win_a2_sig_bad · update.win_launch_blocked · update.win_installer_failed · \
        update.win_payload_mismatch · update.win_image_mismatch · update.win_sac_on · update.win_task_refused · \
        update.recover_agent_missing · update.txn_busy · update.build_info_mismatch · update.no_rollback_asset · \
        update.disk_low · update.clock_suspect · update.rotate_failed · update.verify_failed · \
        update.rollback_ok · update.rollback_failed · update.rollback_blocked · update.journal_corrupt · \
        update.recover_anomaly · update.pack_min_binary_empty · update.ok";
    let want: Vec<&str> = v1122.split('·').map(|s| s.trim()).collect();
    let got: Vec<String> = ErrCode::ALL.iter().filter(|c| **c != ErrCode::PackPlanHuman).map(|c| c.to_string()).collect();
    assert_eq!(want.len(), 37);
    assert_eq!(got, want, "옛 37개의 순서·낱말이 1.1.22 와 같다");
}

/// ③ 새 코드가 닿는 표 전수: 사전 1회 · 낱말 · 분류 · 즉시 통지 대상 아님 · 결과 계약 종류 무변 · 영구 강제(V5·V7)는 여전히 이김.
#[test]
fn v_new_code_tables_1123() {
    assert_eq!(ErrCode::ALL.iter().filter(|c| **c == ErrCode::PackPlanHuman).count(), 1);
    assert_eq!(ErrCode::PackPlanHuman.to_string(), "update.pack_plan_human");
    assert_eq!(failures::classify(ErrCode::PackPlanHuman), Class::HumanWait);
    assert!(!notify::immediate(ErrCode::PackPlanHuman), "즉시 1통 대상 아님");
    // 다른 코드는 HumanWait 가 아니다
    for c in ErrCode::ALL.into_iter().filter(|c| *c != ErrCode::PackPlanHuman) {
        assert_ne!(failures::classify(c), Class::HumanWait, "{c:?}");
    }
    // 영구 강제는 사람 몫보다 앞
    let mut o = nout("rollback", ErrCode::PackPlanHuman, 9);
    o.force_permanent = true;
    let mut m = Map::new();
    notify::apply(&mut m, &o, "r", 10, None);
    assert_eq!(m["failures"]["cysr/stable/t/9"]["class"], "permanent");
    // 사람 몫이 보류가 아닌 길(롤백 원인)로 와도 포기 없는 백오프
    let mut m = Map::new();
    for i in 1..=6u64 {
        notify::apply(&mut m, &nout("rollback", ErrCode::PackPlanHuman, 9), "r", 10, None);
        let e = &m["failures"]["cysr/stable/t/9"];
        assert!(e["class"] == "human_wait" && e["count"] == i && e["next_at"].as_i64().unwrap() < i64::MAX, "{e}");
    }
}

/// F4(적색): 사람 몫 대기 횟수가 **일시 실패 횟수와 같은 칸(count)** 에 쌓인다 — 사람이 42시간 넘게 뒤에 병합하면(6h·12h·24h 뒤 4번째 기록)
/// count = 4 · 그 뒤 첫 일시 실패(예: V3 시한 → 롤백) 1회가 count 5 = `next_at = i64::MAX`(이 릴리스 포기)가 된다. ③ 의 취지(사람 몫을
/// 영구 격리로 보내지 않는다)가 한 걸음 뒤에서 깨진다. 기대 = 사람 몫 대기는 일시 백오프 횟수에 들어가지 않는다(첫 일시 실패 = 6h).
#[test]
fn f4_human_wait_count_poisons_transient_backoff_1123() {
    let mut m = Map::new();
    for i in 0..4 {
        notify::apply(&mut m, &nout("deferred", ErrCode::PackPlanHuman, 9), "r", 1_000 + i, None);
    }
    assert_eq!(m["failures"]["cysr/stable/t/9"]["count"], 4);
    // 사람이 병합 → 다음 시도가 S9 뒤까지 가서 일시 실패로 롤백
    let now = 2_000_000;
    notify::apply(&mut m, &nout("rollback", ErrCode::VerifyFailed, 9), "r", now, None);
    let e = &m["failures"]["cysr/stable/t/9"];
    assert_eq!(
        (e["class"].as_str(), e["next_at"].as_i64()),
        (Some("transient"), Some(now + 6 * 3600)),
        "F4: 사람 몫 4회 뒤 첫 일시 실패가 포기(next_at=i64::MAX)로 감: {e}"
    );
}


/// ③ 판 사이(뒤로): 1.1.23 이 쓴 state.json(새 class 글자 · detail 에 줄바꿈·제어문자·여러 바이트 글자)을 판독 구조체
/// (`check::read_state` — check.rs 는 v1.1.22 와 바이트 같음 = `git diff v1.1.22 -- src/update/check.rs` 빈 출력)가 읽는다 · 1.1.22 식 기록
/// (`apply_1122`)이 그 칸 위에 덮어써도 파싱·격리가 유지된다(영구 = 계속 영구 · 일시 = count 이어 셈 · detail 은 사라짐).
#[test]
fn v_1122_reader_and_writer_over_1123_state_1123() {
    let d = std::env::temp_dir().join(format!("cys-v23-compat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let k9 = check::failure_key("cysr", "stable", "t", 9);
    let detail = notify::fail_detail("S2", &format!("pack-plan 게이트 rc 4: 줄1\n줄2\t\u{7}\u{1b}[31m {}", "한".repeat(300)));
    let mut m = Map::new();
    let mut o = nout("deferred", ErrCode::PackPlanHuman, 9);
    o.fail_detail = detail.clone();
    notify::apply(&mut m, &o, "r", 1_000, None);
    std::fs::write(d.join("state.json"), serde_json::to_vec_pretty(&Value::Object(m.clone())).unwrap()).unwrap();
    let st = check::read_state(&d).expect("1.1.22 판독 구조체가 읽음");
    let f = &st.failures[&k9];
    assert_eq!((f.class.as_str(), f.count, f.next_at), ("human_wait", 1, 1_000 + 6 * 3600));
    // 1.1.22 판독 술어: 영구가 아니면 next_at 로만 판정 → 기다림 중 = 막음(틱마다 다시 받지 않음) · 지난 뒤 = 풀림(무한 격리 아님)
    assert!(f.class != "permanent" && f.next_at > 1_000 + 6 * 3600 - 1 && !(f.next_at > 1_000 + 6 * 3600));
    // 1.1.22 가 같은 키에 일시 롤백을 적는 경우(옛 판이 다시 도는 롤백 뒤)
    apply_1122(&mut m, &nout("rollback", ErrCode::VerifyFailed, 9), "r", 5_000);
    let e = &m["failures"][&k9];
    assert_eq!((e["class"].as_str(), e["count"].as_u64(), e["next_at"].as_i64()), (Some("transient"), Some(2), Some(5_000 + 12 * 3600)), "{e}");
    assert!(e.get("detail").is_none(), "1.1.22 는 칸을 통째로 갈아 쓴다");
    let _ = std::fs::remove_dir_all(&d);
}

// ───────────────────────────── ⑥-c runner-child.log ─────────────────────────────



// ───────────────────────────── 깃발 꺼짐 불변 ─────────────────────────────

/// 깃발 꺼짐에서 도는 길(`check.rs`·`gates.rs`·`auto.rs` S0)이 이번에 바뀐 함수들을 부르지 않는다(정적 핀) — check.rs·gates.rs 는
/// 기준 a3e7d77b8·v1.1.22 와 바이트 같음(`git diff` 빈 출력 · FINDINGS 확인표) · auto.rs 는 `installed_revoked` 결과 구조체의 빈 칸 1줄뿐이고
/// 그 종류는 `notify::apply` 에서 실패 기록을 타지 않는다(위 차등 시험이 출력 같음을 본다).
#[test]
fn v_flagoff_paths_do_not_reach_changed_functions_1123() {
    let changed = ["record_failure", "failures::classify", "rename_rolled_back", "note_child", "append_child_log", "s2_pack_plan_verdict", "PackPlanHuman", "HumanWait", "body_seq", "s2_seq", "human_backoff_after"];
    for (name, src) in [("check.rs", include_str!("check.rs")), ("gates.rs", include_str!("gates.rs")), ("sched.rs", include_str!("sched.rs"))] {
        for c in changed.iter().chain(["fail_detail"].iter()) {
            assert!(!src.contains(c), "{name} 가 {c} 를 부름");
        }
    }
    let auto = include_str!("auto.rs");
    for c in changed {
        assert!(!auto.contains(c), "auto.rs 가 {c} 를 부름");
    }
    assert_eq!(auto.matches("fail_detail").count(), 1, "auto.rs 의 fail_detail = 빈 칸 1줄뿐");
    assert!(auto.contains("fail_detail: String::new(),"));
    // 그 자리의 결과 = installed_revoked · 실패 기록 0 · 출력 = last_result 한 칸(1.1.22 와 같음)
    let mut o = nout("installed_revoked", ErrCode::InstalledRevoked, 8);
    o.to_version = String::new();
    let (mut a, mut b) = (Map::new(), Map::new());
    notify::apply(&mut a, &o, "installed_revoked:8", 77, None);
    apply_1122(&mut b, &o, "installed_revoked:8", 77);
    assert_eq!(Value::Object(a.clone()), Value::Object(b));
    assert_eq!(Value::Object(a), json!({"last_result": {"result_id": "installed_revoked:8", "kind": "installed_revoked", "release_seq": 8}}));
}


