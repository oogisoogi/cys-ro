//! ★1.1.23 묶음 4(TICKET=cysr-1123-autoupdate-flagoff-1214) 시험 — 기존 시험 파일(`tests/update_drainhold_e2e.rs`·
//! `tests/rotate_autorestore_hold.rs`)은 flag-off parity 대조 대상이라 건드리지 않고 여기 둔다(realops 의 자식 모듈 = 사적 칸 접근).

use super::*;
use crate::update::check;
use crate::update::runner::{Outcome, Runner};

/// check.rs:509-517 N8 술어 그대로(영구 ∨ 다음 시도 시각 전) — 키는 그 줄과 같은 `failure_key("cysr", 채널, TARGET, seq)`.
fn n8_blocks(upd: &Path, seq: u64, now: i64) -> bool {
    let st = check::read_state(upd).unwrap();
    st.failures
        .get(&check::failure_key("cysr", "stable", super::super::buildinfo::TARGET, seq))
        .map(|f| f.class == "permanent" || f.next_at > now)
        .unwrap_or(false)
}

/// ④ S2 실패 = 실패 기록 키가 실제 후보 seq(…/9) · N8 이 같은 seq 로 격리를 건다 · 미룸이 실제 stage(`.cysr.app.new-9`)를 지운다.
/// 뮤턴트 U23-S2SEQ(저널 0 그대로 = 1.1.22) = 키 …/0 · `.new-9` 남음 = 적색.
#[cfg(unix)]
#[test]
fn s2_failure_records_real_seq_and_clears_real_stage_1123() {
    let (d, upd, _root, mut ops) = super::tests::recon_rig("u23-s2seq");
    ops.cand.asset.target = super::super::buildinfo::TARGET.into();
    // 자산 URL "" = 1홉 규칙 거부(update.url_refused · 영구) — 망 접근 0 으로 S2 를 실패시킨다.
    let staged = super::super::mac::staged_path(&ops.env.canonical_app, 9);
    std::fs::create_dir_all(staged.join("Contents")).unwrap();
    let o = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops).run();
    match &o {
        Outcome::Deferred(f) => assert!(f.step == "S2" && f.code == ErrCode::UrlRefused, "{f:?}"),
        other => panic!("S2 보류여야 함: {other:?}"),
    }
    let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
    let k9 = check::failure_key("cysr", "stable", super::super::buildinfo::TARGET, 9);
    let k0 = check::failure_key("cysr", "stable", super::super::buildinfo::TARGET, 0);
    assert_eq!(st["failures"][&k9]["class"], "permanent", "실제 seq 키: {st}");
    assert!(st["failures"].get(&k0).is_none(), "…/0 키 없음: {st}");
    assert!(n8_blocks(&upd, 9, super::super::clock::wall_now()), "N8 = 같은 seq 로 격리");
    assert!(!staged.exists(), "미룸이 실제 stage .new-9 를 지움");
    let _ = std::fs::remove_dir_all(&d);
}

/// ④ 팩 단독 갱신(S2 미진입 RealOps) = 종전 그대로 키 …/0 — 팩 영구 실패가 본체 판 키(…/9)를 막지 않는다.
#[cfg(unix)]
#[test]
fn pack_path_without_s2_keeps_seq_zero_1123() {
    let (d, upd, _root, mut ops) = super::tests::recon_rig("u23-packseq");
    ops.cand.asset.target = super::super::buildinfo::TARGET.into();
    let j = super::super::journal::Journal::new("fedcba9876543210fedcba9876543210", 2);
    assert_eq!(j.release_seq, 0);
    ops.record(Some(&j), Kind::Deferred, Some(&Fail::new(ErrCode::BuildInfoMismatch, "PACK", "팩 자동 보류: 시험")));
    let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
    assert_eq!(st["failures"][&check::failure_key("cysr", "stable", super::super::buildinfo::TARGET, 0)]["class"], "permanent", "{st}");
    assert!(!n8_blocks(&upd, 9, super::super::clock::wall_now()), "본체 판 키는 비어 있음");
    let _ = std::fs::remove_dir_all(&d);
}

/// ③ S2 pack-plan 게이트 rc 표 — rc 4 = update.pack_plan_human(사람 몫) · rc 1·2·3·5·26·신호 = 종전 build_info_mismatch(회귀 0) · rc 0 = 통과 ·
/// 사유 = `pack-plan rc=<rc|signal>` 뿐(넷째 고침 Q4 = 자식 출력 글자 0). 뮤턴트 U23-PACKRC4(rc 4 도 BuildInfoMismatch) = 적색.
#[test]
fn s2_pack_plan_rc4_is_human_wait_others_unchanged_1123() {
    assert_eq!(s2_pack_plan_verdict(Some(0)), Ok(()));
    let f = s2_pack_plan_verdict(Some(PACK_PLAN_RC_HUMAN)).unwrap_err();
    assert_eq!((f.code, f.step.as_str(), f.detail.as_str()), (ErrCode::PackPlanHuman, "S2", "pack-plan rc=4"), "{f:?}");
    for (rc, want) in [(Some(1), "pack-plan rc=1"), (Some(2), "pack-plan rc=2"), (Some(3), "pack-plan rc=3"), (Some(5), "pack-plan rc=5"), (Some(26), "pack-plan rc=26"), (None, "pack-plan rc=signal")] {
        let f = s2_pack_plan_verdict(rc).unwrap_err();
        assert_eq!((f.code, f.step.as_str(), f.detail.as_str()), (ErrCode::BuildInfoMismatch, "S2", want), "rc {rc:?}");
    }
}

/// ③ rc 4 상수 = cys 바이너리의 `PACK_PLAN_RC_AUTO_REFUSED` 와 같다(값이 갈라지면 사람 몫이 영구로 되돌아간다) · S2 배선 = 순수 판정 함수.
#[test]
fn pack_plan_rc_constant_and_s2_wiring_pins_1123() {
    let cys = include_str!("../bin/cys.rs");
    assert!(cys.contains(&format!("const PACK_PLAN_RC_AUTO_REFUSED: i32 = {PACK_PLAN_RC_HUMAN};")), "cys.rs rc 상수 갈라짐");
    let src = include_str!("realops.rs");
    let body = &src[src.find("    fn fetch(&mut self, j: &mut Journal) -> Step {").unwrap()..];
    let body = &body[..body.find("\n    fn quiesce(").unwrap()];
    assert!(body.contains("s2_pack_plan_verdict(o.status.code())?;"), "S2 배선(rc 만 · 자식 출력 인자 없음)");
    assert!(!body.contains("\"pack-plan 게이트\""), "옛 고정 문면 판정이 남음");
}

/// ③ 사람 몫 = 보류(deferred)여도 실패 칸(human_wait)을 남겨 N8 이 같은 seq 를 막는다(다음 틱 재다운로드 0) · 백오프 6h→12h→24h→48h→48h(포기 0) ·
/// 같은 기록에 다른 보류(일시)는 종전대로 칸 없음 · 영구는 종전대로 permanent. 뮤턴트 U23-HUMANREC(보류 때 기록 안 함) = 적색.
#[test]
fn human_wait_deferral_records_capped_backoff_1123() {
    use super::super::failures::{self, Class};
    use super::super::notify::{apply, Outcome as NOutcome};
    assert_eq!(failures::classify(ErrCode::PackPlanHuman), Class::HumanWait);
    let o = |code| NOutcome {
        kind: "deferred",
        code,
        component: "cysr".into(),
        channel: "stable".into(),
        target: "t".into(),
        release_seq: 9,
        from_release_seq: 8,
        from_version: "1.1.22".into(),
        to_version: "1.1.23".into(),
        force_permanent: false,
        detail: "pack-plan 게이트 rc 4: 보류".into(),
        fail_detail: String::new(),
        notes_ko: None,
    };
    let mut m = serde_json::Map::new();
    let key = check::failure_key("cysr", "stable", "t", 9);
    let h = 3600i64;
    for (i, want) in [6 * h, 12 * h, 24 * h, 48 * h, 48 * h, 48 * h].iter().enumerate() {
        let now = 1_000_000 + i as i64;
        apply(&mut m, &o(ErrCode::PackPlanHuman), "r", now, None);
        let f = &m["failures"][&key];
        assert_eq!((f["class"].as_str(), f["count"].as_u64()), (Some("human_wait"), Some(i as u64 + 1)), "{f}");
        assert_eq!(f["next_at"].as_i64(), Some(now + want), "{i}회째 백오프");
    }
    assert!(failures::may_retry(Class::HumanWait, 9, 48 * 3600) && !failures::may_retry(Class::HumanWait, 9, 48 * 3600 - 1), "포기 없음 · 48h 고정");
    // 일시 보류 = 종전(칸 없음) · 영구 보류 = 종전(permanent)
    let mut m2 = serde_json::Map::new();
    apply(&mut m2, &o(ErrCode::DiskLow), "r", 1, None);
    assert!(m2.get("failures").is_none(), "{m2:?}");
    apply(&mut m2, &o(ErrCode::BuildInfoMismatch), "r", 1, None);
    assert_eq!(m2["failures"][&key]["class"], "permanent");
}

/// ③ 1.1.22 판독기 호환: 1.1.23 이 적은 human_wait 칸(모르는 class 문자열 + detail 칸)을 `check::read_state`(1.1.22 와 같은 구조체)가 읽고
/// N8 술어는 next_at 로 판정한다 — 기다림 중 = 막음 · 지난 뒤 = 풀림.
#[test]
fn v1122_reader_reads_human_wait_entry_1123() {
    let d = std::env::temp_dir().join(format!("cys-u23-compat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let key = check::failure_key("cysr", "stable", super::super::buildinfo::TARGET, 9);
    let body = json!({"failures": {key.clone(): {"class": "human_wait", "count": 1, "next_at": 5000, "detail": "S2: pack-plan 게이트 rc 4: …"}}});
    std::fs::write(d.join("state.json"), serde_json::to_vec(&body).unwrap()).unwrap();
    let st = check::read_state(&d).expect("1.1.22 구조체가 읽음");
    let f = &st.failures[&key];
    assert_eq!((f.class.as_str(), f.count, f.next_at), ("human_wait", 1, 5000));
    assert!(n8_blocks(&d, 9, 4999) && !n8_blocks(&d, 9, 5000));
    let _ = std::fs::remove_dir_all(&d);
}

/// ⑥ 실패 칸에 사유: 롤백(원인 V3 · 250자 사유) = `failures[키].detail` = 「V3: …」 200자 · 원인 코드·class 는 종전 · last_defer(48자)는
/// 무변화 · 사유 없는 결과(fail_detail 빈 값)는 종전 모양(detail 칸 없음). 뮤턴트 U23-FDETAIL = 적색.
#[cfg(unix)]
#[test]
fn failure_entry_carries_step_and_reason_1123() {
    let (d, upd, _root, mut ops) = super::tests::recon_rig("u23-fdetail");
    ops.cand.asset.target = super::super::buildinfo::TARGET.into();
    let mut j = super::super::journal::Journal::new("fedcba9876543210fedcba9876543210", 2);
    j.release_seq = 9;
    let long = format!("세션 좌석 불일치 {}", "가".repeat(250));
    ops.record(Some(&j), Kind::Rollback, Some(&Fail::new(ErrCode::VerifyFailed, "V3", long.clone())));
    let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
    let f = &st["failures"][&check::failure_key("cysr", "stable", super::super::buildinfo::TARGET, 9)];
    assert_eq!((f["class"].as_str(), f["count"].as_u64()), (Some("transient"), Some(1)), "{st}");
    let det = f["detail"].as_str().expect("detail 칸");
    assert_eq!(det, "V3: verify_failed", "넷째 고침 Q1·Q4: 단계 + 오류코드 낱말뿐(Fail.detail 자유 글 0)");
    assert_eq!(st["last_result"]["kind"], "rollback_ok");
    // 사유 없음 = 종전 모양(칸 3개)
    let mut m = serde_json::Map::new();
    let mut o = super::super::notify::Outcome {
        kind: "rollback",
        code: ErrCode::VerifyFailed,
        component: "cysr".into(),
        channel: "stable".into(),
        target: "t".into(),
        release_seq: 5,
        from_release_seq: 4,
        from_version: String::new(),
        to_version: String::new(),
        force_permanent: false,
        detail: String::new(),
        fail_detail: String::new(),
        notes_ko: None,
    };
    super::super::notify::apply(&mut m, &o, "r", 1, None);
    assert_eq!(m["failures"]["cysr/stable/t/5"].as_object().unwrap().len(), 3, "종전 모양: {m:?}");
    // S2 보류(영구)도 단계·사유가 남는다
    o.kind = "deferred";
    o.code = ErrCode::UrlRefused;
    o.release_seq = 6;
    o.fail_detail = super::super::notify::fail_detail("S2", "url");
    super::super::notify::apply(&mut m, &o, "r", 1, None);
    assert_eq!(m["failures"]["cysr/stable/t/6"]["detail"], "S2: url");
    let _ = std::fs::remove_dir_all(&d);
}



/// 예외 길(복구기 `--recover` · auto.rs:224-246): 1.1.22 가 쓴 비종결 저널(S2 성공 뒤 S4 중단 · release_seq 9 · 저널 형식 무변경 =
/// journal.rs·runner.rs 가 v1.1.22 와 바이트 같음)을 1.1.23 RealOps 가 이어받아 ReleaseAndDefer 로 정리한다 — 실제 stage `.new-9` 지움 ·
/// 원인(RotateFailed 일시) = 실패 칸 없음(종전과 같음) · 패닉 0.
#[cfg(unix)]
#[test]
fn recover_continues_a_1122_journal_1123() {
    use super::super::journal::{self, State};
    let (d, upd, _root, mut ops) = super::tests::recon_rig("u23-recover");
    ops.cand.asset.target = super::super::buildinfo::TARGET.into();
    let t = "fedcba9876543210fedcba9876543210";
    journal::advance(&upd, t, 2, State::Locked, |_| {}).unwrap();
    journal::advance(&upd, t, 2, State::Fetched, |n| n.release_seq = 9).unwrap();
    journal::advance(&upd, t, 2, State::Drained, |_| {}).unwrap();
    let staged = super::super::mac::staged_path(&ops.env.canonical_app, 9);
    std::fs::create_dir_all(staged.join("Contents")).unwrap();
    let o = Runner::new(&upd, t, 2, &mut ops).recover();
    assert!(matches!(&o, Outcome::Deferred(f) if f.step == "recover"), "{o:?}");
    assert_eq!(journal::read(&upd).journal().unwrap().state, State::Deferred);
    assert!(!staged.exists(), "저널 seq 9 의 stage 지움");
    let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
    assert!(st.get("failures").map_or(true, |f| f.as_object().is_some_and(|o| o.is_empty())), "일시 원인 = 실패 칸 없음: {st}");
    let _ = std::fs::remove_dir_all(&d);
}

/// F3(V · master#3dbd8a01 ②): S2 망 미도달 = 일시(rotate_failed) · 크기 쪽(curl rc 63 = --max-filesize · 「본문 상한 초과」) = 종전 영구 ·
/// S2 일시 보류도 실패 칸(백오프)을 남긴다 — 같은 seq 망 실패 2회: 첫 실패 뒤 next_at(6h) 전에는 N8 이 막아 러너가 돌지 않음(= 다시 받기 0) ·
/// next_at 뒤 둘째 실패 = count 2 · 12h. S2 밖 보류(S5 등)는 종전대로 칸 없음. 뮤턴트 U23-S2NET(미도달 = 영구) · U23-S2COUNT(S2 일시 보류 칸 0) = 적색.
#[cfg(unix)]
#[test]
fn s2_net_unreachable_is_transient_with_backoff_1123() {
    for d in ["curl rc Some(28)", "curl rc Some(6)", "curl rc Some(7)", "HTTP 503", "HTTP 404", "응답 머리 판독 불가", "curl 실행: No such file"] {
        assert_eq!(s2_net_code(d), ErrCode::RotateFailed, "{d}");
    }
    for d in ["curl rc Some(63)", "본문 상한 초과"] {
        assert_eq!(s2_net_code(d), ErrCode::DlSizeMismatch, "{d}");
    }
    let src = include_str!("realops.rs");
    let body = &src[src.find("    fn fetch(&mut self, j: &mut Journal) -> Step {").unwrap()..];
    let body = &body[..body.find("\n    fn quiesce(").unwrap()];
    assert!(body.contains("super::net::NetErr::Unreachable(d) => fail(s2_net_code(&d), \"S2\", d),"), "S2 배선");
    assert!(body.contains("return Err(fail(ErrCode::DlSizeMismatch, \"S2\", format!(\"{} ≠ {}\", got.bytes.len(), a.size)));"), "진짜 크기 불일치 = 영구 그대로");

    let (d, upd, _root, mut ops) = super::tests::recon_rig("u23-s2net");
    ops.cand.asset.target = super::super::buildinfo::TARGET.into();
    ops.s2_seq = Some(9);
    let j = super::super::journal::Journal::new("fedcba9876543210fedcba9876543210", 2);
    let t0 = super::super::clock::wall_now();
    ops.record(Some(&j), Kind::Deferred, Some(&Fail::new(s2_net_code("curl rc Some(28)"), "S2", "curl rc Some(28)")));
    let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
    let k9 = check::failure_key("cysr", "stable", super::super::buildinfo::TARGET, 9);
    let e = &st["failures"][&k9];
    assert_eq!((e["class"].as_str(), e["count"].as_u64(), e["detail"].as_str()), (Some("transient"), Some(1), Some("S2: rotate_failed")), "{st}");
    let n1 = e["next_at"].as_i64().unwrap();
    assert!(n1 >= t0 + 6 * 3600 && n1 <= super::super::clock::wall_now() + 6 * 3600, "6h 백오프");
    assert_eq!(st["last_defer"]["code"], "update.rotate_failed", "last_defer 는 종전 모양");
    // 둘째 틱(next_at 전) = N8 이 막음 → 러너 미실행 = 다시 받기 0 · next_at 뒤 = 풀림
    assert!(n8_blocks(&upd, 9, n1 - 1) && !n8_blocks(&upd, 9, n1));
    ops.record(Some(&j), Kind::Deferred, Some(&Fail::new(ErrCode::RotateFailed, "S2", "HTTP 503")));
    let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
    let e = &st["failures"][&k9];
    assert_eq!(e["count"].as_u64(), Some(2));
    assert!(e["next_at"].as_i64().unwrap() >= t0 + 12 * 3600, "12h");
    // 크기 쪽 = 영구(종전)
    ops.s2_seq = Some(10);
    ops.record(Some(&j), Kind::Deferred, Some(&Fail::new(s2_net_code("본문 상한 초과"), "S2", "본문 상한 초과")));
    let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
    assert_eq!(st["failures"][&check::failure_key("cysr", "stable", super::super::buildinfo::TARGET, 10)]["class"], "permanent");
    // S2 밖 일시 보류(S5) = 종전대로 칸 없음
    ops.s2_seq = Some(11);
    ops.record(Some(&j), Kind::Deferred, Some(&Fail::new(ErrCode::RotateFailed, "S5", "일정 명령 실행 중 1개")));
    let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
    assert!(st["failures"].get(check::failure_key("cysr", "stable", super::super::buildinfo::TARGET, 11)).is_none(), "{st}");
    let _ = std::fs::remove_dir_all(&d);
}




/// codex 1R C3: 극단 count(u64::MAX · u32::MAX · u32::MAX+1)·now(i64::MAX 근처)·class 넘나듦에서 패닉 0 · count ≤ FAIL_COUNT_MAX ·
/// next_at ≥ now(과거로 안 감김). 뮤턴트 U23-SATURATE(일반 연산) = 넘침 패닉 = 적색.
#[test]
fn failure_count_and_next_at_saturate_1123() {
    use super::super::notify::{apply, Outcome as NOutcome, FAIL_COUNT_MAX};
    let o = |kind: &'static str, code| NOutcome {
        kind,
        code,
        component: "cysr".into(),
        channel: "stable".into(),
        target: "t".into(),
        release_seq: 9,
        from_release_seq: 8,
        from_version: String::new(),
        to_version: String::new(),
        force_permanent: false,
        detail: String::new(),
        fail_detail: String::new(),
        notes_ko: None,
    };
    let k = "cysr/stable/t/9";
    for cls in ["transient", "human_wait"] {
        for c in [u64::MAX, u32::MAX as u64, u32::MAX as u64 + 1, FAIL_COUNT_MAX as u64] {
            for now in [1_000_000i64, i64::MAX - 10, i64::MAX] {
                for (kind, code) in [("rollback", ErrCode::VerifyFailed), ("deferred", ErrCode::PackPlanHuman), ("deferred_s2", ErrCode::RotateFailed)] {
                    let mut m = serde_json::Map::new();
                    m.insert("failures".into(), json!({k: {"class": cls, "count": c, "next_at": 5}}));
                    apply(&mut m, &o(kind, code), "r", now, None);
                    let e = &m["failures"][k];
                    let n = e["count"].as_u64().unwrap();
                    assert!(n >= 1 && n <= FAIL_COUNT_MAX as u64, "{cls} {c} {now} {kind}: {e}");
                    assert!(e["next_at"].as_i64().unwrap() >= now, "과거로 감김: {cls} {c} {now} {kind}: {e}");
                }
            }
        }
    }
}




/// 넷째 고침(master#2cafae78 Q7 가): 자식 글 영속 0 — 표식 `U23MARK-…` 을 ⑴ 자식 stdout·stderr(실제 자식 실행 · rc 4) ⑵ 자식 글이 섞일 수 있는 Fail 사유
/// (롤백 V3 · 롤백 실패 = failures.detail 만 남는 길)에 싣고, 보류(last_defer 도 남는 1.1.22 길)는 실제 고정 사유 경로(pack-plan rc · 팩 자동 보류 낱말 · mac 검증 고정 문구)로 기록한 뒤 → 갱신 폴더 **모든 파일**에 표식 0 ·
/// runner-child.log 없음 · last_defer 는 고정 사유 경로(pack-plan rc · 팩 자동 보류 낱말 · mac 검증 고정 문구)만. 뮤턴트 U23-CHILDTEXT = 적색.
#[cfg(unix)]
#[test]
fn child_text_is_never_persisted_1123() {
    use std::os::unix::fs::PermissionsExt;
    const MARK: &str = "U23MARK-7f3a";
    let (d, upd, _root, mut ops) = super::tests::recon_rig("u23-mark");
    ops.cand.asset.target = super::super::buildinfo::TARGET.into();
    ops.s2_seq = Some(9);
    // ⑴ 실제 자식: stdout·stderr 에 표식 · rc 4
    let exe = d.join("kid");
    std::fs::write(&exe, format!("#!/bin/sh\necho 'pack-auto-hold: {MARK} .new 병치'\necho 'pack-auto-hold: {MARK}' >&2\nexit 4\n")).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let o = ops.child(&exe, &PACK_PLAN_GATE_ARGS).unwrap();
    let f_s2 = s2_pack_plan_verdict(o.status.code()).unwrap_err();
    let hold = pack_auto_hold_word(&String::from_utf8_lossy(&o.stderr)).unwrap();
    assert_eq!(hold, "팩 자동 보류: other");
    assert_eq!(pack_auto_hold_word("error: pack-auto-hold: 원격 팩 1.1.0 계획 = 자동 허용 밖(.new 병치 1건 x)").as_deref(), Some("팩 자동 보류: merge_new"));
    assert_eq!(pack_auto_hold_word("x"), None);
    let mac = no_child_text(Fail::new(ErrCode::MacCodesignFail, "S2", format!("codesign {MARK}")));
    assert_eq!(mac.detail, "codesign 검증 실패");
    // ⑵ 기록 — 고정 사유 경로 + 자유 글 사유(표식) 전부
    let mut j = super::super::journal::Journal::new("fedcba9876543210fedcba9876543210", 2);
    ops.record(Some(&j), Kind::Deferred, Some(&f_s2));
    ops.record(Some(&j), Kind::Deferred, Some(&Fail::new(ErrCode::BuildInfoMismatch, "PACK", hold.clone())));
    ops.record(Some(&j), Kind::Deferred, Some(&mac));
    j.release_seq = 9;
    for (kind, f) in [
        (Kind::Rollback, Fail::new(ErrCode::VerifyFailed, "V3", format!("V3 {MARK} doctor 항목"))),
        (Kind::RollbackFailed, Fail::new(ErrCode::RecoverAnomaly, "RB_SWAPPED", MARK)),
    ] {
        ops.record(Some(&j), kind, Some(&f));
    }
    let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
    for e in st["failures"].as_object().unwrap().values() {
        let det = e["detail"].as_str().unwrap_or("");
        assert!(det.split_once(": ").is_some_and(|(_, w)| ErrCode::ALL.iter().any(|c| c.word() == w)), "detail = 단계 + 오류코드 낱말뿐: {det}");
    }
    // 갱신 폴더 전부(하위 포함) 표식 0 · runner-child.log 없음
    fn walk(p: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
            let q = e.path();
            if q.is_dir() { walk(&q, out) } else { out.push(q) }
        }
    }
    let mut files = Vec::new();
    walk(&upd, &mut files);
    assert!(!files.is_empty());
    for f in &files {
        let b = std::fs::read(f).unwrap_or_default();
        assert!(!String::from_utf8_lossy(&b).contains(MARK), "표식이 남음: {} → {}", f.display(), String::from_utf8_lossy(&b));
        assert_ne!(f.file_name().and_then(|n| n.to_str()), Some("runner-child.log"));
    }
    let _ = std::fs::remove_dir_all(&d);
}
