//! 갱신기 V4 「기록만」 — 실 `cys doctor --json` 판독 끝-끝(TICKET=cysr-1122-v4 · 1.1.22).
//!
//! `tests/update_drainhold_e2e.rs` 에 있던 V4 T7 단언(실 바이너리 doctor 를 기준선·사후 둘 다 V4 가 읽음 + doctor JSON 꼴 핀)을 이 파일로
//! 옮겼다 — 그 파일은 1.1.21 과 바이트 같아야 `scripts/tests/u1122-flagoff-parity.sh`(깃발 꺼짐 = 1.1.21 끝-끝 대조)가 성립한다.
//! 실 `RealOps::baseline`·`post_verify` 가 실 `cys` 실행 파일(옛 판 = 러너 사본 자리 · 새 판 = 설치 폴더 `cys.exe` 사본)로 doctor 를 돌린다.
//! 기판 = 윈 흉내(`Os::Win` · 맥 codesign 실물 회피 — lib T3 장치와 같은 선택) · 데몬 RPC = 대역(V4 기록은 RPC 를 쓰지 않는다) ·
//! 판정(V1~V9) 결과는 보지 않는다(V4 기록은 `post_verify` 의 사후 doctor 바로 다음에 남고 판정 전이다).
#![cfg(target_os = "macos")]

use cys::update::journal::{Journal, Os};
use cys::update::realops::{Candidate, Env, RealOps, DOCTOR_V4_FILE};
use cys::update::runner::Ops;
use serde_json::{json, Value};
use std::path::PathBuf;

const CYS: &str = env!("CARGO_BIN_EXE_cys");

#[test]
fn v4_reads_real_cys_doctor_on_baseline_and_post() {
    for (k, _) in std::env::vars() {
        if k.starts_with("CYS_") || k.starts_with("CLAUDE") || k.starts_with("AITERM") || k.starts_with("CMUX") {
            std::env::remove_var(k);
        }
    }
    let root = PathBuf::from(format!("/private/tmp/cysv4e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("h");
    let upd = home.join(".cys/update");
    let inst = root.join("inst");
    for p in [&upd, &home.join(".cys/pack"), &inst] {
        std::fs::create_dir_all(p).unwrap();
    }
    // 실 doctor 가 실제 홈(~/.cys)을 읽지 않게 — 이 시험 바이너리는 이 시험 하나뿐이라 프로세스 env 를 바꿔도 겹치는 시험이 없다.
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_STATE_HOME", home.join("st"));
    std::env::set_var("CYS_SOCKET", root.join("none.sock"));
    // 새 판 = 설치 폴더 cys.exe(윈 기판 자리) = 같은 실 바이너리 사본
    let new = inst.join("cys.exe");
    std::fs::copy(CYS, &new).unwrap();
    let bytes = std::fs::read(&new).unwrap();
    let sha = {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(&bytes))
    };
    let bi: Value = serde_json::from_slice(&std::process::Command::new(CYS).args(["build-info", "--json"]).output().unwrap().stdout).unwrap();
    // 기준선(S5b)은 팩의 판과 지문을 읽는다 — 실제 설치가 쓰는 두 표지를 둔다.
    std::fs::write(home.join(".cys/pack/.pack-version"), bi["bundled_pack"]["version"].as_str().unwrap()).unwrap();
    std::fs::write(home.join(".cys/pack/.pack-embed-hash"), bi["bundled_pack"]["digest"].as_str().unwrap()).unwrap();
    let asset = serde_json::from_value(json!({
        "url": "", "size": 0, "sha256": "", "max_unpacked": 0, "target": bi["target"], "release_seq": bi["release_seq"], "build_id": bi["build_id"],
        "payload_manifest": [{"path": "cys.exe", "size": bytes.len(), "sha256": sha}],
    }))
    .unwrap();
    let cand = Candidate {
        asset,
        version: "9.9.9".into(),
        release_seq: bi["release_seq"].as_u64().unwrap_or(0),
        installed_revoked: false,
        notes_ko: None,
        feed_rev: None,
        envelope_sha256: None,
        envelope_signed_at: None,
        release_b64: None,
        release_sig_b64: None,
    };
    let build_id = bi["build_id"].as_str().unwrap_or("").to_string();
    let env = Env {
        os: Os::Win,
        update_dir: upd.clone(),
        cys_root: home.join(".cys"),
        daemon_state_dir: home.join("st"),
        canonical_app: root.join("app"),
        install_dir: inst.clone(),
        channel: "stable".into(),
        old_cys: PathBuf::from(CYS),
        rpc: Box::new(move |m, _| match m {
            "system.identify" => Ok(json!({"daemon_pid": std::process::id(), "build_id": build_id})),
            "system.ping" => Ok(json!({})),
            "org.status" => Ok(json!({"surfaces": []})),
            "schedule.status" => Ok(json!({"jobs": []})),
            other => Err(format!("rpc {other}")),
        }),
        settle_secs: 0,
        dry_run: false,
        counsel_dir: Some(root.join("counsel")),
    };
    let mut ops = RealOps::new(env, "t:1".into(), cand, "1.1.21".into());
    let j = Journal::new("0123456789abcdef0123456789abcdef", 1);
    ops.baseline(&j).expect("기준선(S5b) — 실 cys doctor 기준선 관측");
    let _ = ops.post_verify(&j, false); // 판정 결과는 보지 않는다(위 머리말)

    // ★1.1.21 T7(TICKET=cysr-1121-v4) 옮김: 실 `cys doctor`(기준선·사후 둘 다 실 바이너리)를 V4 가 실제로 읽었다 — 판독 불가가 아니다.
    let v4: Value = serde_json::from_slice(&std::fs::read(upd.join(DOCTOR_V4_FILE)).expect("doctor-v4.json 기록 없음")).unwrap();
    let last = v4.as_array().and_then(|a| a.last()).cloned().unwrap_or(Value::Null);
    assert_eq!((last["baseline"].as_str(), last["post"].as_str(), last["rollback"].as_bool()), (Some("read"), Some("read"), Some(false)), "V4 실물 판독: {v4}");
    // 출력 꼴 핀: doctor JSON 최상위에 `checks` 를 넣으면 1.1.8~1.1.20 러너(옛 V4 = 막는 판정 · `checks` 만 읽음)가 사후만 읽어 FAIL 있는
    //   기기를 전부 되돌린다 — 넣지 마라.
    let doc: Value = serde_json::from_slice(&std::process::Command::new(CYS).args(["doctor", "--json"]).env("HOME", &home).output().unwrap().stdout).unwrap();
    assert!(doc["items"].is_array() && doc.get("checks").is_none(), "doctor --json 꼴: {doc}");

    let _ = std::fs::remove_dir_all(&root);
}
