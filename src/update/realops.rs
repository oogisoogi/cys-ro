//! 러너 실행층 — 실 맥·윈(설계 AUTO-UPDATE-118 §3-1 ~ §3-12 의 부작용 전부). 상태기계·되감기 판단은 [`super::runner`] 가 하고, 여기는
//! 각 단계의 실물 동작만 한다(멱등 · 실패 = [`Fail`] 사전 코드).
//!
//! - 데몬 RPC·좌석 사실은 호출자(cys 바이너리)가 주입한다([`Env::rpc`]) — lib 는 소켓 클라이언트를 갖지 않는다.
//! - 자식 명령(`drain`·`rotate --stop-only|--skip-drain --txn`·`build-info`)은 전부 위임 토큰을 인자 + env `CYS_UPDATE_TXN` 으로 넘긴다(§3-2).
//! - ★실 설치본·실 `~/.cys` 에 닿는 경로는 전부 [`Env`] 의 칸에서 온다 — 시험·VM 은 그 칸을 격리 폴더로 준다(§7-2).
//! - 정직: 이 파일의 전 단계를 한 번에 도는 실행은 VM M1~M3 · 윈 W1~W4 몫이다(이 맥에서 실 교체 0 · 단계별 순수 부품은 각 모듈 시험).

use super::errors::ErrCode;
use super::journal::{Journal, Os, PrevInstaller};
use super::runner::{attempt_for, Attempt, Canon, Fail, Kind, Ops, Step};
use super::verify::{self, Baseline, Expect, PackId, Post, SeatKey};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub type Rpc = Box<dyn Fn(&str, Value) -> Result<Value, String>>;

pub struct Env {
    pub os: Os,
    /// 갱신 상태 폴더(저널·잠금·보류 로그·백업).
    pub update_dir: PathBuf,
    /// `~/.cys`(팩·사용자 트리 뿌리).
    pub cys_root: PathBuf,
    /// 데몬 상태 폴더(맥 `~/.local/state/cys` · 윈 `%LOCALAPPDATA%\cys` — 윈은 설치 폴더와 같다).
    pub daemon_state_dir: PathBuf,
    /// 맥 정식 자리 번들(`/Applications/cysr.app` · 시험 = `CYS_UPDATE_APP_PATH`).
    pub canonical_app: PathBuf,
    /// 윈 설치 폴더.
    pub install_dir: PathBuf,
    pub channel: String,
    /// 지금(옛) 판 `cys` 실행 파일 — 러너 사본(설치본 밖).
    pub old_cys: PathBuf,
    pub rpc: Rpc,
    /// S5 정착 창(초).
    pub settle_secs: u64,
    pub dry_run: bool,
    /// 상담소 신호 폴더(`counsel/updates.jsonl` · [`super::notify::counsel_dir`]) — 시험 = 격리 폴더.
    pub counsel_dir: Option<PathBuf>,
}

/// 후보(S0 판정에서 뽑은 것 · 복구기가 다시 읽을 수 있게 `candidate.json` 으로 남긴다).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Candidate {
    pub asset: super::feed::Asset,
    pub version: String,
    pub release_seq: u64,
    pub installed_revoked: bool,
    #[serde(default)]
    pub notes_ko: Option<String>,
    /// ★2판(codex 1R C11): 수용 기록 재료(S11 durable commit) + U 서명 본문(base64)·서명 — 없으면 S11 이 실패한다(DONE 0).
    #[serde(default)]
    pub feed_rev: Option<u64>,
    #[serde(default)]
    pub envelope_sha256: Option<String>,
    #[serde(default)]
    pub envelope_signed_at: Option<i64>,
    #[serde(default)]
    pub release_b64: Option<String>,
    #[serde(default)]
    pub release_sig_b64: Option<String>,
}

pub const CANDIDATE_FILE: &str = "candidate.json";

impl Candidate {
    pub fn from_outcome(o: &super::feed::FeedOutcome) -> Option<Candidate> {
        Some(Candidate {
            asset: o.asset.clone()?,
            version: o.version.clone().unwrap_or_default(),
            release_seq: o.release_seq?,
            installed_revoked: o.installed_revoked,
            notes_ko: o.notes_ko.clone(),
            feed_rev: o.feed_rev,
            envelope_sha256: o.envelope_sha256.clone(),
            envelope_signed_at: o.envelope_signed_at,
            release_b64: o.release_b64.clone(),
            release_sig_b64: o.release_sig_b64.clone(),
        })
    }
}

/// ★4판(Fable 3R M7·n4): `~/.cys` 바로 아래 팩 임시 자리(내려받기·풀기·적용 잠금) — 스냅샷·재구성 대조 제외.
pub const PACK_TRANSIENT: &[&str] = &[".pack-download", ".pack-staging", ".pack-apply.lock"];

/// ★4판: `pack-plan` 게이트 인자(S2 stage · 윈 S9b · 팩 단독 공통 · 설계 §3-5/§3-8 「사용자 소유 행이 RefreshUser|MergeUser|Keep 밖이면 보류」).
/// 1~3판의 `["pack-plan", "--json"]` 은 clap 이 거부(`--json` 없음 · rc 2)해 게이트가 **늘 실패**했다(맥 S2 보류 · 윈 S9b 롤백 · 팩 단독 보류) —
/// cys 시험 `pack_plan_gate_args_parse` 가 실 파서로 이 인자를 핀한다.
pub const PACK_PLAN_GATE_ARGS: [&str; 2] = ["pack-plan", "--auto"];

/// ★1.1.23 F3(독립 검증 V · master#3dbd8a01 ②): S2 자산 받기의 `NetErr::Unreachable` 분류(순수) — 종전엔 전부 `dl_size_mismatch`(영구)였다.
/// ④ 로 실패 키가 실제 seq 가 되자 망 일시 장애(curl rc ≠ 0 · HTTP 200 아님 · 응답 머리 판독 불가) 1회가 그 릴리스를 영구 격리했다.
/// 크기 쪽(`--max-filesize` 초과 = curl rc 63 · 「본문 상한 초과」 · net.rs:137) = 종전 영구 · 그 밖 = `rotate_failed`(일시 · 새 낱말 0 —
/// 사전 고정 유지) · S2 일시 보류는 백오프 칸을 남긴다([`RealOps::record`] 의 `deferred_s2`).
pub(crate) fn s2_net_code(detail: &str) -> ErrCode {
    if super::mutant("U23-S2NET") || detail == "본문 상한 초과" || detail == "curl rc Some(63)" {
        ErrCode::DlSizeMismatch
    } else {
        ErrCode::RotateFailed
    }
}

/// ★1.1.23 ③: `cys pack-plan --auto` 의 「자동 허용 밖(사람 몫)」 rc — `src/bin/cys.rs` `PACK_PLAN_RC_AUTO_REFUSED` 와 같은 값(핀 시험).
pub const PACK_PLAN_RC_HUMAN: i32 = 4;
/// ★1.1.23 ③ · 넷째 고침(master#2cafae78 Q4): S2 stage 새 판 `pack-plan --auto` 결과 판정(순수) — rc 0 = 통과 · rc 4 =
/// `update.pack_plan_human`(사람 몫 · 영구 격리 아님) · 그 밖(신호 종료 None 포함) = 종전 `update.build_info_mismatch`.
/// 사유 = `pack-plan rc=<rc|signal>` — **자식 출력 글자는 싣지 않는다**(state.json 영속 0 · 1.1.24 에서 형으로 막는 경계와 함께 재설계).
pub(crate) fn s2_pack_plan_verdict(rc: Option<i32>) -> Step {
    if rc == Some(0) {
        return Ok(());
    }
    let rcs = rc.map(|r| r.to_string()).unwrap_or_else(|| "signal".into());
    let code = if rc == Some(PACK_PLAN_RC_HUMAN) && !super::mutant("U23-PACKRC4") { ErrCode::PackPlanHuman } else { ErrCode::BuildInfoMismatch };
    Err(fail(code, "S2", format!("pack-plan rc={rcs}")))
}

/// 보존 자산 파일 이름(`installers/<seq>/`).
pub const REL_BODY: &str = "release.json";
pub const REL_SIG: &str = "release.json.minisig";
pub const SETUP: &str = "setup.exe";
pub const SETUP_SIG: &str = "setup.exe.sig";

/// 재검증된 보존 판(★2판 C10).
#[derive(Debug, Clone)]
pub struct VerifiedRelease {
    pub manifest: Vec<super::feed::PayloadEntry>,
    /// 설치기 sha256(`need_installer` 일 때만).
    pub setup_sha256: Option<String>,
}

/// ★2판(codex 1R C10): `installers/<seq>/` 를 **쓸 때마다** 재검증 — U 서명 본문(서식·키·서명) · 본문 seq = 폴더 seq · 이 대상 행 ·
/// (`need_installer`) 설치기 바이트 sha256 = 본문 행 · A2 서명. 하나라도 어긋나면 Err(임의 파일을 놓아도 신뢰하지 않는다).
pub fn verify_installer_dir(dir: &Path, seq: u64, need_installer: bool) -> Result<VerifiedRelease, String> {
    let body = std::fs::read(dir.join(REL_BODY)).map_err(|e| format!("{REL_BODY}: {e}"))?;
    let sig = std::fs::read(dir.join(REL_SIG)).map_err(|e| format!("{REL_SIG}: {e}"))?;
    let kr = super::keys::UpdateKeyring::embedded()?;
    verify_installer_dir_with(dir, seq, need_installer, &body, &sig, &kr)
}

pub fn verify_installer_dir_with(
    dir: &Path,
    seq: u64,
    need_installer: bool,
    body: &[u8],
    sig: &[u8],
    kr: &super::keys::UpdateKeyring,
) -> Result<VerifiedRelease, String> {
    let rb = super::feed::verify_release_body(body, sig, "cysr", kr)?;
    if rb.release_seq != seq {
        return Err(format!("본문 seq {} ≠ 폴더 {seq}", rb.release_seq));
    }
    let a = rb.assets.values().find(|a| a.target == super::buildinfo::TARGET).ok_or("이 대상 행 없음")?;
    let manifest = a.payload_manifest.clone().unwrap_or_default();
    let setup_sha256 = if need_installer {
        let bytes = std::fs::read(dir.join(SETUP)).map_err(|e| format!("{SETUP}: {e}"))?;
        if super::feed::sha256_hex(&bytes) != a.sha256 {
            return Err("설치기 sha256 ≠ 본문 행".into());
        }
        let s = std::fs::read(dir.join(SETUP_SIG)).map_err(|e| format!("{SETUP_SIG}: {e}"))?;
        if kr.verify_any(super::keys::Purpose::WinAsset, &bytes, &s, rb.signed_at).is_err() {
            return Err("설치기 A2 서명 불일치".into());
        }
        Some(a.sha256.clone())
    } else {
        None
    };
    Ok(VerifiedRelease { manifest, setup_sha256 })
}

/// ★후속 2판 ⑫(설계 §3-7 ② · §6-1 불변 본문 보관소): 설치판 롤백 자산 받아 채우기 — `installers/<seq>/` 가 재검증을 통과하면 그대로
/// (Ok(false)) · 아니면 ① 보관소 `cysr/releases/<seq>.json(.minisig)`(U 서명 · `get_feed` = 피드 뿌리 기준 상대 경로) → 서명·서식·seq 검증
/// ② 그 본문의 이 대상 행 `url`(설치기 · 크기·sha256 = 본문 행) · `a2_sig_url`(A2 서명) → ③ 임시 자리(`installers/.<seq>.fill.tmp`)에 접점
/// 파일 4개(`release.json`·`.minisig`·`setup.exe`·`setup.exe.sig` = 설치 링크·S11 과 같은 이름)를 내구 쓰기 → [`verify_installer_dir_with`]
/// 재검증 → `installers/<seq>` 로 rename + 폴더 fsync = Ok(true). 어느 단계든 실패 = Err(사유 · 자리 무변경).
pub fn fill_installer_dir(
    update_dir: &Path,
    seq: u64,
    kr: &super::keys::UpdateKeyring,
    get_feed: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    get_asset: &dyn Fn(&str, u64) -> Result<Vec<u8>, String>,
) -> Result<bool, String> {
    // ★후속 3판 ②: 본문 받기·검증 · 4파일 놓기 = 설치 링크(`install_link::preserve_installer`)와 **같은 함수**(한 벌) — 러너 몫 = 설치기를
    //   본문 행 url 에서 받는 것뿐.
    let dst = update_dir.join("installers").join(seq.to_string());
    if seq != 0 {
        if let (Ok(b), Ok(s)) = (std::fs::read(dst.join(REL_BODY)), std::fs::read(dst.join(REL_SIG))) {
            if verify_installer_dir_with(&dst, seq, true, &b, &s, kr).is_ok() {
                return Ok(false);
            }
        }
    }
    let pe = |e: super::install_link::PreserveErr| format!("{}: {}", e.reason, e.detail);
    let (body, sig, row) = super::install_link::fetch_archive_body(seq, kr, get_feed).map_err(|e| format!("보관소 본문 — {}", pe(e)))?;
    let sig_url = row.a2_sig_url.clone().ok_or("보관소 본문 행에 a2_sig_url 없음")?;
    let setup = get_asset(&row.url, row.size).map_err(|e| format!("설치기: {e}"))?;
    if setup.len() as u64 != row.size || super::feed::sha256_hex(&setup) != row.sha256 {
        return Err("설치기 크기·sha256 ≠ 보관소 본문 행".into());
    }
    let a2 = get_asset(&sig_url, 4096).map_err(|e| format!("설치기 A2 서명: {e}"))?;
    super::install_link::place_installer_files(update_dir, seq, &body, &sig, &setup, &a2, kr).map(|_| true).map_err(|e| format!("받은 자산 — {}", pe(e)))
}

/// 실 네트워크(피드 뿌리 보관소 + 자산 1홉 규칙)로 [`fill_installer_dir`] — 러너 S0(N7)·S2·S8·RB 공용 · Err = 사유 1줄.
pub fn fill_rollback_assets_net(update_dir: &Path, seq: u64) -> Result<bool, String> {
    let kr = super::keys::UpdateKeyring::embedded()?;
    let base = super::net::feed_base(cfg!(debug_assertions), |k| std::env::var(k).ok());
    let get_feed = |rel: &str| super::net::fetch_feed_file(&base, rel).map(|f| f.bytes).map_err(|e| format!("{e:?}"));
    let get_asset = |url: &str, max: u64| super::net::fetch(url, super::url::Hop::AssetFirst, max).map(|f| f.bytes).map_err(|e| format!("{e:?}"));
    fill_installer_dir(update_dir, seq, &kr, &get_feed, &get_asset).map_err(|e| format!("설치판 롤백 자산 받기(보관소): {e}"))
}

pub struct RealOps {
    pub env: Env,
    pub token: String,
    /// S0 후보(행 포함) — 러너 시작 전에 호출자가 채운다(복구기 = `candidate.json`).
    pub cand: Candidate,
    pub old_version: String,
    /// S4 시작 때의 좌석(저장 지시 대상) — S3 가 그 뒤 생긴 좌석을 가른다.
    q0: Option<super::quiesce::Token>,
    q1: Option<super::quiesce::Token>,
    b0: Option<Baseline>,
    /// ★2판 C9: 마지막 `rotate` 자식의 실제 종료 코드(V3 restore_rc — 상수 0 대신).
    last_rotate_rc: Option<i32>,
    /// 마지막 V3 에서 상한까지 세션이 비어 있던 좌석의 역할(자리 대조로 통과 · `state.json` 기록).
    session_unverified: Vec<String>,
    /// ★4판(Fable 3R M5): 재구성이 판정한 판의 `cys`(복원 뒤 재기동에 쓴다).
    recon_exe: Option<PathBuf>,
    /// ★후속 2판: 직전 재구성이 새 판으로 판정했나.
    recon_new: bool,
    /// ★4판(Fable 3R n1): 팩 단독 갱신의 새 팩 판(dry-run 판독) — 결과 기록 `to_version`.
    pack_to: Option<String>,
    /// ★1.1.22 깃발(cysr-1122-gates-s5-1203 · 설계 §13-9): 이 러너가 S5 「일정 명령 0」 재확인·S6 끝 임대 갱신을 하는가 — 기본 false =
    /// 1.1.21 길(S5 = 토큰 비교만 · S6 = 갱신 RPC 없음). 자동 러너가 S0 판정에 쓴 깃발([`super::auto::relax_of`])을 넣는다 — 판정과 같은
    /// 스냅샷(실행 중 깃발을 꺼도 이 러너는 켬으로 끝까지 · 데몬이 칸을 안 실으면 S5 「모름」 = 보류). 복구기·팩 단독 = false(S5·S6 미도달).
    pub n4_relax: bool,
    /// ★1.1.23 ④(TICKET=cysr-1123-autoupdate-flagoff-1214): 이 RealOps 가 S2(`fetch`)에 들어간 후보 자산의 release_seq. S2 가 실패하면 저널
    /// release_seq 는 아직 0(대입은 S2 성공 끝)이라 실패 기록 키·stage 지우기가 `…/0`·`.new-0` 으로 빗나갔다. 팩 단독 갱신(별도 RealOps ·
    /// `fetch` 미호출)은 None 그대로 = 종전 0(팩 결과를 본체 판 키에 적지 않는다).
    s2_seq: Option<u64>,
    /// 시험 전용: 재구성의 정식 자리 판정(맥 codesign·윈 서명 본문)을 대신한다 — true = 옛 판. 그 밖 경로(시도 판정·대조·정지·복원·
    /// 재기동)는 실물 그대로.
    #[cfg(test)]
    pub judge_is_old: Option<bool>,
    /// 시험 전용: 자산 받기(github 1홉 규칙 URL 을 시험 파일로).
    #[cfg(test)]
    pub asset_get: Option<Box<dyn Fn(&str, u64) -> Result<Vec<u8>, String>>>,
    /// 시험 전용(★후속 3판 m1): 정식 자리 판정(맥 codesign 실물) · 사후 검증 V1~V9(좌석·doctor·codesign 실물) 주입 — 그 밖은 실물.
    #[cfg(test)]
    pub canon_override: Option<Canon>,
    #[cfg(test)]
    pub verify_ok: bool,
    /// 시험 전용(codex skt6a-r1): 되감기 옛 번들 판정(맥 codesign·build-info 실물)을 대신한다 — 그 밖(점검·종료·재기동)은 실물.
    #[cfg(test)]
    pub old_bundle_override: Option<PathBuf>,
}

fn fail(code: ErrCode, step: &str, d: impl Into<String>) -> Fail {
    Fail::new(code, step, d)
}

/// ★넷째 고침(master#2cafae78 Q1): mac 검증 실패의 사유 중 자식(codesign·번들 `build-info`) 출력으로 만든 것을 고정 문구로 바꾼다(mac.rs 무변경 ·
/// 단계·코드는 그대로).
fn no_child_text(f: Fail) -> Fail {
    let d = match f.code {
        ErrCode::MacCodesignFail => "codesign 검증 실패",
        ErrCode::MacCdhashMismatch => "cdhash 불일치",
        ErrCode::BuildInfoMismatch => "build-info 불일치",
        _ => return f,
    };
    Fail::new(f.code, &f.step, d)
}

impl RealOps {
    pub fn new(env: Env, token: String, cand: Candidate, old_version: String) -> RealOps {
        RealOps {
            env,
            token,
            cand,
            old_version,
            q0: None,
            q1: None,
            b0: None,
            last_rotate_rc: None,
            session_unverified: Vec::new(),
            recon_exe: None,
            recon_new: false,
            pack_to: None,
            n4_relax: false,
            s2_seq: None,
            #[cfg(test)]
            judge_is_old: None,
            #[cfg(test)]
            asset_get: None,
            #[cfg(test)]
            canon_override: None,
            #[cfg(test)]
            verify_ok: false,
            #[cfg(test)]
            old_bundle_override: None,
        }
    }

    fn asset(&self) -> Result<&super::feed::Asset, Fail> {
        Ok(&self.cand.asset)
    }

    /// ★1.1.23 ④: 결과 기록·stage 지우기에 쓸 본체 판 — 저널 값이 있으면 그것 · S2 실패(저널 0)면 S2 에 들어간 자산의 seq · 그 밖 0.
    fn body_seq(&self, j: &Journal) -> u64 {
        if j.release_seq != 0 || super::mutant("U23-S2SEQ") {
            return j.release_seq;
        }
        self.s2_seq.unwrap_or(0)
    }

    /// stage 자리 = S2 가 만든 `stage/<S1 txn>`. ★후속 2판(codex 1R #1·#6 · agy 1R #4): 열쇠 = **저널의 `origin_txn`**(S1 에서 정하고 인수·
    /// 재구성이 보존 · 소문자 32-hex 만) — 시도 기록(`attempt.json`)은 더 이상 경로 재료가 아니다(형식 검사 없는 값의 `../..` 결합 = 재귀 삭제
    /// 탈출이었다). 원점이 없거나 형식 밖 = None(복구기 토큰을 원점으로 가장하지 않는다 · 보존·삭제 0).
    fn stage_dir(&self, j: &Journal) -> Option<PathBuf> {
        let o = if super::mutant("U2-STAGETXN") { j.txn_id.as_str() } else { j.origin_txn.as_str() };
        super::journal::valid_txn(o).then(|| self.env.update_dir.join("stage").join(o))
    }

    /// stage 삭제(검증된 원점만 · 실물이 `update/stage/` 바로 아래 실 폴더일 때만 — 심볼릭 링크·밖으로 해소되는 경로 = 무접촉).
    fn remove_stage(&self, j: &Journal) {
        let Some(p) = self.stage_dir(j) else { return };
        let _ = super::snapshot::remove_dir_within(&self.env.update_dir.join("stage"), &p);
    }

    /// S11 몫 = ① 새 판 서명 본문(+윈 설치기·A2 서명) `installers/<seq>/` 원자 보존·재검증 ② 수용 기록 durable 쓰기 — 정상 S11([`Ops::commit`])
    /// 과 ★후속(Fable 5R n17) 새 판 재구성 종결([`Ops::accept_reconstructed`])이 함께 쓴다.
    fn accept_release(&self, j: &Journal) -> Step {
        self.preserve_release(j)?;
        let c = &self.cand;
        let acc = super::feed::AcceptedFeed {
            feed_rev: c.feed_rev.ok_or_else(|| fail(ErrCode::RotateFailed, "S11", "후보에 feed_rev 없음"))?,
            envelope_sha256: c.envelope_sha256.clone().ok_or_else(|| fail(ErrCode::RotateFailed, "S11", "후보에 봉투 sha256 없음"))?,
            feed_release_seq: c.release_seq,
            installed_release_seq: c.release_seq,
            signed_at: c.envelope_signed_at.ok_or_else(|| fail(ErrCode::RotateFailed, "S11", "후보에 signed_at 없음"))?,
            at: super::clock::wall_now(),
        };
        super::feed::write_accepted(&super::check::accepted_path(&self.env.update_dir, "cysr", &self.env.channel), &acc)
            .map_err(|e| fail(ErrCode::RotateFailed, "S11", format!("수용 기록: {e}")))?;
        Ok(())
    }

    fn installers_dir(&self, seq: u64) -> PathBuf {
        self.env.update_dir.join("installers").join(seq.to_string())
    }

    /// 자식 명령(위임 토큰 동반 · ★2판 C1: 인자 `--txn` 과 env 를 함께 — 위임 계약 ⓪).
    fn child(&self, exe: &Path, args: &[&str]) -> Result<std::process::Output, Fail> {
        let mut c = crate::hidden_command(exe);
        c.args(args);
        let participant = matches!(args.first(), Some(&("rotate" | "init-pack" | "pack-update" | "pack-plan")));
        if participant && !args.contains(&"--txn") {
            c.args(["--txn", self.token.as_str()]);
        }
        c.env(super::lock::ENV_TXN, &self.token).stdin(std::process::Stdio::null());
        c.output().map_err(|e| fail(ErrCode::RotateFailed, "child", format!("{}: {e}", exe.display())))
    }

    fn rotate(&mut self, exe: &Path, stop_only: bool) -> Step {
        let mut args = vec!["rotate", "--skip-drain", "--txn", self.token.as_str()];
        if stop_only {
            args.push("--stop-only");
        }
        let o = self.child(exe, &args)?;
        if !stop_only {
            self.last_rotate_rc = Some(o.status.code().unwrap_or(-1));
        }
        // ★1.1.11: rc 25 = 끝까지 돌았고 복원만 일부 보류(`cys restore` 1·90·91 · 부서) — 교체는 끝났다. 판정은 V3 가 좌석을 재서 한다.
        if o.status.success() || (!stop_only && o.status.code() == Some(verify::ROTATE_RC_RESTORE_PARTIAL)) {
            Ok(())
        } else {
            Err(fail(ErrCode::RotateFailed, if stop_only { "S7" } else { "S10" }, format!("rotate rc {:?}", o.status.code())))
        }
    }

    /// T6b S7 앞 점검: 옛 데몬(org.status)에 입양 칸이 있을 때만 스테이지 번들의 cysd 로 `--adopt-check --as-bundle <정식>`
    /// (교체 뒤 정식 자리 기준 신원) — 막힘·해석 실패(새 판이 점검을 모름) = Err(S7).
    fn seat_adopt_precheck(&self, j: &Journal) -> Step {
        // ★codex skt6a-r1 #3: 응답 없음·모양 다름 = 막힘(S6 보류) — 「입양 칸 없음」(노브 끔)만 점검 없음.
        let Some(sa) = seat_adopt_status((self.env.rpc)("org.status", json!({}))).map_err(|d| fail(ErrCode::RotateFailed, "S6", d))? else {
            return Ok(());
        };
        let pending: Vec<String> = sa["pending"].as_array().map(|a| a.iter().filter_map(|p| p["skid"].as_str().map(str::to_string)).collect()).unwrap_or_default();
        let staged = super::mac::staged_path(&self.env.canonical_app, j.release_seq);
        super::mac::verify_signature_pin(&staged).map_err(no_child_text)?;
        let canon = self.env.canonical_app.to_string_lossy().into_owned();
        let o = self.child(&staged.join("Contents/MacOS/cysd"), &["--adopt-check", "--json", "--as-bundle", &canon])?;
        // ★넷째 고침: 사유 = 고정 낱말(`seat_adopt_precheck_blocked`·`…_unreadable`) + rc 만 — 자식 JSON 의 skid·사유 글은 싣지 않는다.
        let already = seat_adopt_precheck_verdict(o.status.code(), &o.stdout, &pending)
            .map_err(|d| fail(ErrCode::RotateFailed, "S6", format!("{} rc={:?}", d.split(':').next().unwrap_or("seat_adopt_precheck"), o.status.code())))?;
        if !already.is_empty() {
            eprintln!("[update] S6 입양 점검: 지금 데몬도 못 다루는 미결 seatkeep {}개({}) — 막힘으로 세지 않음", already.len(), already.join(", "));
        }
        Ok(())
    }

    /// 되감기로 돌아갈 옛 번들(맥) — `rb_swap` 과 같은 판정(서명 핀 통과 후보 중 신원 = 옛 판인 **유일한** 것) · 못 고름 = None.
    fn rb_old_bundle(&self, j: &Journal) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(p) = &self.old_bundle_override {
            return Some(p.clone());
        }
        let recorded = j.prev_bundle.as_ref().map(|p| PathBuf::from(&p.path));
        let cands: Vec<(PathBuf, Option<super::mac::Ident>)> =
            super::mac::prev_candidates(&self.env.canonical_app, Path::new(&j.stage_path), j.from_release_seq, recorded.as_deref())
                .into_iter()
                .map(|c| {
                    let id = if super::mac::verify_signature_pin(&c).is_ok() { super::mac::bundle_ident(&c) } else { None };
                    (c, id)
                })
                .collect();
        super::mac::pick_unique_old(&cands, &self.expect_old())
    }

    /// T6b 되감기 전 판정(무접촉): 정식 자리가 새 판이고 되돌아갈 옛 번들의 cysd 가 `--adopt-check` 를 모르면(JSON 아님) true =
    /// 데몬을 멈춘 뒤 `--end-keepers` 대상. ★codex skt6a-r1 #1: 이 판정은 데몬을 멈추기 **전에** 한다. 옛 번들을 못 고르면(= 이어지는
    /// `rb_swap` 도 같은 판정으로 실패) 끝내지 않는다(산 채 사람 필요 = 종전 · 끝내면 되감기 실패 + 좌석 손실 · skt6 경미 6).
    fn old_unaware_for_rollback(&mut self, j: &Journal) -> bool {
        if self.canonical(j) != Canon::New {
            return false;
        }
        let Some(old) = self.rb_old_bundle(j).filter(|b| b.join("Contents/MacOS/cysd").is_file()) else { return false };
        let aware = self
            .child(&old.join("Contents/MacOS/cysd"), &["--adopt-check", "--json"])
            .ok()
            .is_some_and(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).is_ok_and(|v| v.is_object()));
        !aware
    }

    /// T6b 새 판 cysd `--end-keepers`(데몬이 멈춘 뒤). ★codex skt6a-r1 #2: 「끝남 확인」 = rc 0 + JSON `failed` 빈 배열 — 그 밖(rc 1·rc 3
    /// 상한 초과·실행 실패·해석 실패) = Err(사유). 데몬이 소켓을 지운 직후 잠금을 놓기 전이면 rc 3 → 200ms 간격 3초까지 다시(skt6 경미 8).
    fn end_keepers_confirmed(&mut self) -> Result<String, String> {
        let new_cysd = self.env.canonical_app.join("Contents/MacOS/cysd");
        let t0 = std::time::Instant::now();
        loop {
            let o = self.child(&new_cysd, &["--end-keepers", "--json"]).map_err(|f| format!("실행 실패: {}", f.detail))?;
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            match o.status.code() {
                Some(3) if t0.elapsed() < std::time::Duration::from_secs(3) => {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                Some(0) if serde_json::from_str::<serde_json::Value>(&out).is_ok_and(|v| v["failed"].as_array().is_some_and(|a| a.is_empty())) => {
                    return Ok(out);
                }
                rc => return Err(format!("rc {rc:?} {out}")),
            }
        }
    }

    /// 새 판 `cys` 경로.
    /// 되감기를 시작하지 않는다 — 새 판 데몬을 다시 띄워(산 seatkeep 입양) 좌석을 살리고 RB_FAILED(사람 필요)로 정직하게 남긴다(무한 대기 아님).
    fn refuse_rollback(&mut self, why: &str) -> Fail {
        let r = match self.rotate(&self.new_cys(), false) {
            Ok(()) => "새 판 데몬 복원됨".to_string(),
            Err(f) => format!("새 판 데몬 복원 실패({})", f.detail),
        };
        eprintln!("[update] RB_PREPARED: 되감기 멈춤 · {r} · {why}");
        fail(ErrCode::RollbackBlocked, "RB_PREPARED", format!("{why} — 되감기 안 함 · {r}"))
    }

    fn new_cys(&self) -> PathBuf {
        match self.env.os {
            Os::Mac => self.env.canonical_app.join("Contents/MacOS/cys"),
            Os::Win => self.env.install_dir.join("cys.exe"),
        }
    }

    fn expect_new(&self) -> Result<super::mac::Ident, Fail> {
        let a = self.asset()?;
        Ok(super::mac::Ident { release_seq: a.release_seq, build_id: a.build_id.clone(), target: a.target.clone() })
    }

    fn expect_old(&self) -> super::mac::Ident {
        let b = super::buildinfo::build_info();
        super::mac::Ident { release_seq: b.release_seq, build_id: b.build_id.clone(), target: b.target.to_string() }
    }

    /// S3 기준 토큰 — 저장을 마친 좌석이 턴을 끝내며 내는 꼬리 출력이 정착 창만큼 잦아든 뒤의 출력 세대(설계 §3-3 「drain 이 쓴 출력은 제외」).
    /// 상한을 넘겨도 판단은 S5 몫이다(계속 출력 중이면 거기서 보류).
    fn settled_token(&self, mut base: super::quiesce::Token) -> Result<super::quiesce::Token, Fail> {
        let cap = std::time::Instant::now() + std::time::Duration::from_secs(super::quiesce::TAIL_CAP_SECS);
        let mut prev = base.clone();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(self.env.settle_secs));
            let now = self.token_now()?;
            let done = super::quiesce::output_settled(&prev, &now) || std::time::Instant::now() >= cap;
            super::quiesce::rebase_output(&mut base, &now);
            if done {
                return Ok(base);
            }
            prev = now;
        }
    }

    fn token_now(&self) -> Result<super::quiesce::Token, Fail> {
        let v = (self.env.rpc)("update.seat_token", json!({"txn": self.token})).map_err(|e| fail(ErrCode::RotateFailed, "S5", e))?;
        serde_json::from_value(v).map_err(|e| fail(ErrCode::RotateFailed, "S5", e.to_string()))
    }

    /// 좌석 키 집합(V3 · B0) — 재기동으로 바뀌는 surface 번호 대신 역할·등록 세션·에이전트.
    fn seats(&self) -> Result<std::collections::BTreeSet<SeatKey>, Fail> {
        let org = (self.env.rpc)("org.status", json!({})).map_err(|e| fail(ErrCode::VerifyFailed, "V3", e))?;
        Ok(seats_from_org(&org))
    }

    /// V3 좌석 — 새 데몬은 등록 세션을 물려받지 않아 SessionStart 훅이 다시 채울 때까지 빈 값이다. rotate 가 복원을 끝낸(rc 0) 뒤 세션만 빈 동안
    /// 상한까지 기다린다 · 상한을 넘기면 지금 좌석으로 판정하고 그 역할을 기록한다(rc 25 는 세션을 대조하지 않으므로 한 번만 읽는다).
    fn settled_seats(&mut self, b0: &Baseline) -> Result<std::collections::BTreeSet<SeatKey>, Fail> {
        self.session_unverified.clear();
        let cap = std::time::Instant::now() + SESSION_WAIT;
        loop {
            let seats = self.seats()?;
            if self.last_rotate_rc != Some(0) {
                return Ok(seats);
            }
            let verify::SeatMatch::SessionPending(roles) = verify::seat_match(&b0.seats, &seats) else { return Ok(seats) };
            if std::time::Instant::now() >= cap {
                self.session_unverified = roles;
                return Ok(seats);
            }
            std::thread::sleep(SESSION_POLL);
        }
    }

    /// ★2판(codex 1R C9): doctor 실행·판독 실패를 「FAIL 0」 으로 접지 않는다 — 관측 실패 = `doctor_unavailable` FAIL 1건(기준선에서도
    /// 실패였으면 새 FAIL 아님). ★1.1.21(TICKET=cysr-1121-v4): 실제 꼴 `items` 를 읽는다(1.1.8~1.1.20 은 없는 `checks` 를 찾아 늘 판독 불가 =
    /// V4 공허 통과) · 종료 코드는 보지 않는다(FAIL 이 있으면 doctor 는 rc 1 — 그때가 바로 읽어야 할 때다).
    fn doctor_obs(&self, exe: &Path) -> DoctorObs {
        let read = self.child(exe, &["doctor", "--json"]).ok().and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok()).and_then(|v| doctor_read(&v));
        match read {
            Some(r) => DoctorObs { fail: r.fails(), read: Some(r) },
            None => DoctorObs { fail: [DOCTOR_UNAVAILABLE.to_string()].into(), read: None },
        }
    }

    /// ★2판 C9: 기판 표지 실측 — 맥 = 정식 자리 번들 CDHash(codesign -dvvv) · 윈 = 설치 폴더 cys.exe sha256. 관측 실패 = Err.
    fn platform_mark(&self) -> Result<String, Fail> {
        match self.env.os {
            Os::Mac => {
                let out = crate::hidden_command("/usr/bin/codesign")
                    .args(["-dvvv"])
                    .arg(&self.env.canonical_app)
                    .output()
                    .map_err(|e| fail(ErrCode::VerifyFailed, "V1", e.to_string()))?;
                let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
                super::macupdate::parse_cdhash(&text).ok_or_else(|| fail(ErrCode::VerifyFailed, "V1", "CDHash 판독 불가"))
            }
            Os::Win => super::snapshot::sha256_file(&self.env.install_dir.join("cys.exe")).map(|(s, _)| s).map_err(|e| fail(ErrCode::VerifyFailed, "V1", e)),
        }
    }

    /// ★2판 C9: 금지 내장 잡 실측 = 데몬 `schedule.status` 의 잡 id ∩ [`verify::FORBIDDEN_JOBS`] · 판독 실패 = `observe_failed`(V6 실패).
    fn forbidden_jobs(&self) -> Vec<String> {
        match (self.env.rpc)("schedule.status", json!({})) {
            Ok(v) => v["jobs"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|j| j["id"].as_str())
                        .filter(|id| verify::FORBIDDEN_JOBS.contains(id))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_else(|| vec!["observe_failed".into()]),
            Err(_) => vec!["observe_failed".into()],
        }
    }

    /// 옛 설치·원격 팩은 내장 지문이 없을 수 있다. 판은 필수이고, 있는 지문을 못 읽은 것은 부재와 다르다.
    fn pack_id(&self) -> Option<PackId> {
        let p = self.env.cys_root.join("pack");
        let version = std::fs::read_to_string(p.join(crate::pack::PACK_VERSION_FILE)).ok()?.trim().to_string();
        if version.is_empty() {
            return None;
        }
        let digest = match std::fs::read_to_string(p.join(crate::pack::PACK_EMBED_HASH_FILE)) {
            // 「deferred:」 = 사용자 글을 먼저 보관하지 못해 그 파일만 미룬 설치 — 팩의 판과 지문은 같다. 되돌린 뒤 옛 판이 다시 설치하며 붙이기도 한다.
            Ok(s) => match s.trim().trim_start_matches(crate::pack::EMBED_HASH_DEFERRED).trim() {
                "" => return None,
                d => d.to_string(),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(_) => return None,
        };
        Some(PackId { version, digest })
    }

    fn snapshot_roots(&self) -> Vec<(&'static str, PathBuf)> {
        vec![("state", self.env.daemon_state_dir.clone()), ("cys", self.env.cys_root.clone())]
    }

    /// `~/.cys` 뿌리 안에서 스냅샷 대상(§3-5 표 「팩」·「사용자 소유 트리」 행) — 그 밖(계정 폴더·대화 기록·갱신 폴더)은 뺀다.
    pub fn cys_filter(rel: &str) -> bool {
        let first = rel.split('/').next().unwrap_or_default();
        // ★4판(Fable 3R M7·n4): 팩 내려받기·풀기 임시 자리·적용 잠금은 스냅샷·재구성 대조 대상이 아니다(일시 차이 = 거짓 「어긋남」 · 49 MiB 사본)
        if PACK_TRANSIENT.contains(&first) {
            return false;
        }
        first == "pack"
            || first.starts_with("pack-dept-")
            || first.starts_with(".pack-")
            || first == "local"
            || matches!(first, ".install-manifest.json" | ".last-app-version" | ".pending-restore" | ".pack-accepted.json")
    }

    /// 상태 폴더 안 보호·제외 판정(윈 = 페이로드 매니페스트 경로도 보호 · ⓐ).
    /// S11 보존(★2판 C11): `installers/.<seq>.tmp` 에 본문·서명(+윈 설치기·서명)을 쓰고 재검증한 뒤 `installers/<seq>` 로 rename.
    /// 이미 있고 재검증 통과 = 그대로(멱등).
    fn preserve_release(&self, j: &Journal) -> Step {
        let f = |d: String| fail(ErrCode::RotateFailed, "S11", d);
        let seq = self.cand.release_seq;
        let need_inst = self.env.os == Os::Win;
        let dst = self.installers_dir(seq);
        if verify_installer_dir(&dst, seq, need_inst).is_ok() {
            return Ok(());
        }
        let e = base64::engine::general_purpose::STANDARD;
        use base64::Engine;
        let body = e.decode(self.cand.release_b64.as_deref().ok_or_else(|| f("후보에 서명 본문 없음".into()))?.trim()).map_err(|x| f(x.to_string()))?;
        let sig = e.decode(self.cand.release_sig_b64.as_deref().ok_or_else(|| f("후보에 본문 서명 없음".into()))?.trim()).map_err(|x| f(x.to_string()))?;
        let parent = dst.parent().ok_or_else(|| f("installers 부모 없음".into()))?;
        let tmp = parent.join(format!(".{seq}.tmp"));
        let _ = std::fs::remove_dir_all(&tmp);
        super::ensure_private_dir(&tmp).map_err(f)?;
        super::journal::durable_write(&tmp.join(REL_BODY), &body).map_err(f)?;
        super::journal::durable_write(&tmp.join(REL_SIG), &sig).map_err(f)?;
        if need_inst {
            let stage = self.stage_dir(j).ok_or_else(|| f("저널 원점 txn 없음 — stage 자리 모름".into()))?;
            super::snapshot::durable_copy(&stage.join(SETUP), &tmp.join(SETUP)).map_err(f)?;
            super::snapshot::durable_copy(&stage.join(SETUP_SIG), &tmp.join(SETUP_SIG)).map_err(f)?;
        }
        verify_installer_dir(&tmp, seq, need_inst).map_err(|e| f(format!("보존본 재검증: {e}")))?;
        if dst.exists() {
            std::fs::remove_dir_all(&dst).map_err(|e| f(e.to_string()))?;
        }
        std::fs::rename(&tmp, &dst).map_err(|e| f(e.to_string()))?;
        super::journal::sync_dir(parent).map_err(f)
    }

    /// 상태 폴더 + `~/.cys`(팩·사용자 트리) 파일 단위 복원(RB_RESTORED · 재구성 공용).
    fn restore_trees(&self, root: &Path, step: &str, qkey: &str, want_st: Option<&str>, want_cy: Option<&str>) -> Step {
        let q = super::snapshot::quarantine_dir(&self.env.update_dir, qkey);
        let payload: std::collections::BTreeSet<String> = self
            .asset()
            .ok()
            .and_then(|a| a.payload_manifest.as_ref())
            .map(|m| m.iter().map(|e| super::payload::norm(&e.path)).collect())
            .unwrap_or_default();
        let st_prot = move |rel: &str| super::snapshot::is_excluded(rel) || payload.contains(&super::payload::norm(rel));
        super::snapshot::restore(&self.env.daemon_state_dir, &root.join("state"), &q.join("state"), &st_prot, want_st)
            .map_err(|e| fail(ErrCode::RollbackBlocked, step, e))?;
        let cys_prot = |rel: &str| !RealOps::cys_filter(rel);
        super::snapshot::restore_in(&self.env.cys_root, &root.join("cys"), &q.join("cys"), &RealOps::cys_filter, &cys_prot, want_cy)
            .map_err(|e| fail(ErrCode::RollbackBlocked, step, e))?;
        Ok(())
    }

    fn state_filter(&self) -> impl Fn(&str) -> bool + '_ {
        let payload: std::collections::BTreeSet<String> = self
            .asset()
            .ok()
            .and_then(|a| a.payload_manifest.as_ref())
            .map(|m| m.iter().map(|e| super::payload::norm(&e.path)).collect())
            .unwrap_or_default();
        move |rel: &str| !super::snapshot::is_excluded(rel) && !payload.contains(&super::payload::norm(rel))
    }
}

/// `org.status` → 좌석 키(순수 · 끝난 좌석 제외).
pub fn seats_from_org(org: &Value) -> std::collections::BTreeSet<SeatKey> {
    org["surfaces"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|s| s["exited"].as_bool() != Some(true))
                // ★2판(codex 1R C9): 데몬 재기동을 넘는 surface 고유 id 가 org.status 에 없다(surface_id·display_no 는 재기동마다
                //   바뀜) — 좌석 주소 = 역할(role · 배선 권위)이고 `surface_uuid` 칸에는 그 사실을 `role:` 접두로 적는다(UUID 인 척 0).
                //   `dept` = 행의 `dept`(없으면 빈 값 — 에이전트 이름을 넣지 않는다) · 에이전트 이름은 `session_id` 와 함께 따로 대조.
                .map(|s| SeatKey {
                    surface_uuid: format!("role:{}", s["role"].as_str().unwrap_or("")),
                    role: s["role"].as_str().unwrap_or("").to_string(),
                    dept: s["dept"].as_str().unwrap_or("").to_string(),
                    session_id: format!(
                        "{}|{}",
                        s["agent"].as_str().unwrap_or(""),
                        s["registered_session_id"].as_str().unwrap_or("")
                    ),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// ★3판(Fable 2R N2): V2 「cysd 1개」 = **이 설치본 본부 소켓이 스스로 밝힌 데몬 1개** — `system.identify.daemon_pid` 가 살아 있고 이름이
/// cysd(.exe)이며 같은 사용자일 때 1 · 그 밖(응답 없음·죽음·다른 이름) 0. 부서 데몬·다른 설치본 데몬은 계수 밖(이 맥 `pgrep -x cysd` = 21 ·
/// 2판의 「이 사용자 cysd 전수」 는 부서가 있는 기계에서 V2·RB_VERIFIED 를 결정론으로 떨어뜨렸다).
pub fn hq_daemon_count(identify: &Value) -> u32 {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let Some(pid) = identify["daemon_pid"].as_u64().and_then(|p| u32::try_from(p).ok()) else { return 0 };
    let mut sys = System::new();
    let me = Pid::from_u32(std::process::id());
    let them = Pid::from_u32(pid);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[me, them]), true, ProcessRefreshKind::nothing().with_user(UpdateKind::Always));
    let Some(p) = sys.process(them) else { return 0 };
    let n = p.name().to_string_lossy();
    let named = n == "cysd" || n.eq_ignore_ascii_case("cysd.exe");
    let same_user = match (sys.process(me).and_then(|x| x.user_id()), p.user_id()) {
        (Some(a), Some(b)) => a == b,
        _ => true, // 판정 불가(윈 일부) = 이름·생존으로만
    };
    u32::from(named && same_user)
}

/// doctor 판독 불가 표지(기준선·사후 FAIL 집합에 들어가는 이름).
pub const DOCTOR_UNAVAILABLE: &str = "doctor_unavailable";
/// ★1.1.21 V4 기록 파일(갱신 폴더 · 갱신 잠금을 쥔 러너만 쓴다 · 스냅샷·복원 대상 밖 — [`RealOps::cys_filter`] 에 `update` 없음).
pub const DOCTOR_V4_FILE: &str = "doctor-v4.json";
const V4_KEEP: usize = 10;
const V4_ITEMS_MAX: usize = 16;
const V4_BYTES_MAX: usize = 128 * 1024;
const V4_NAME_CHARS: usize = 64;
const V4_DETAIL_CHARS: usize = 120;
const V4_STATUS_CHARS: usize = 16;

fn clip_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// `cys doctor --json` 판독(순수): 이름 → 상태(대문자) · FAIL 항목 이름 → detail(앞 120자).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoctorRead {
    pub status: std::collections::BTreeMap<String, String>,
    pub detail: std::collections::BTreeMap<String, String>,
}

impl DoctorRead {
    pub fn fails(&self) -> BTreeSet<String> {
        self.status.iter().filter(|(_, s)| s.as_str() == "FAIL").map(|(n, _)| n.clone()).collect()
    }
}

/// 한 번의 doctor 관측: FAIL 집합(판독 불가 = `{doctor_unavailable}`) + 판독 결과(판독 불가 = None).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoctorObs {
    pub fail: BTreeSet<String>,
    pub read: Option<DoctorRead>,
}

fn status_rank(s: &str) -> u8 {
    match s {
        "FAIL" => 4,
        "WARN" => 3,
        "SKIP" => 2,
        "OK" => 1,
        _ => 0,
    }
}

/// `cys doctor --json` 최상위 `items[]{name,status,detail}`(생산 = cys.rs `run_doctor` · doctor --json 이 처음 생긴 때부터 같은 꼴) →
/// [`DoctorRead`]. 배열이 아니면 None(= 판독 불가). 이름이 문자열 아닌 항목은 건너뛴다 · 같은 이름이 둘이면 나쁜 상태가 이긴다.
/// 뮤턴트 U2-V4ITEMS = 고치기 전 판독(없는 `checks` 를 찾음).
pub fn doctor_read(v: &Value) -> Option<DoctorRead> {
    let key = if super::mutant("U2-V4ITEMS") { "checks" } else { "items" };
    let arr = v[key].as_array()?;
    let mut r = DoctorRead::default();
    for c in arr {
        let Some(name) = c["name"].as_str() else { continue };
        let name = clip_chars(name, V4_NAME_CHARS);
        let st = clip_chars(&c["status"].as_str().unwrap_or("").to_ascii_uppercase(), V4_STATUS_CHARS);
        if r.status.get(&name).map(|old| status_rank(old) >= status_rank(&st)).unwrap_or(false) {
            continue;
        }
        if st == "FAIL" {
            r.detail.insert(name.clone(), clip_chars(c["detail"].as_str().unwrap_or(""), V4_DETAIL_CHARS));
        } else {
            r.detail.remove(&name);
        }
        r.status.insert(name, st);
    }
    Some(r)
}

/// `cys doctor --json` → FAIL 항목 이름 집합(순수 · 판독 불가 = 빈 집합).
pub fn doctor_fails(v: &Value) -> BTreeSet<String> {
    doctor_read(v).map(|r| r.fails()).unwrap_or_default()
}

/// ★1.1.21 V4 기록 1건(순수 · 사실만 — 분류는 읽는 쪽 표 DESIGN-V4 D4-1): `before` = 기준선 상태(null = 기준선에 그 이름 없음) ·
/// `baseline` = read | unavailable | legacy(기준선 칸 이전 기록) · `post` = read | unavailable.
#[allow(clippy::too_many_arguments)]
pub fn v4_entry(
    at: i64,
    txn: &str,
    rollback: bool,
    resumed: bool,
    from_seq: u64,
    to_seq: u64,
    b0_fail: &BTreeSet<String>,
    b0_status: Option<&std::collections::BTreeMap<String, String>>,
    post: &DoctorObs,
) -> Value {
    // ★1.1.22 r1(TICKET=cysr-1122-v4 · codex 고칠 것 2 · 884 R2): 사후 판독 불가(`doctor_unavailable`)를 새 FAIL 로 적는 것은 **기준선이 읽혔을 때만**
    //   (DESIGN-V4 D4 「기준선이 읽혔을 때」 · D4-1 unavailable/legacy = 대조 불가) — legacy 기준선 ∧ 사후 불가가 거짓 새 FAIL 을 만들던 길 차단.
    let new_fail: Vec<&String> = post.fail.difference(b0_fail).filter(|n| b0_status.is_some() || n.as_str() != DOCTOR_UNAVAILABLE).collect();
    let baseline = match b0_status {
        Some(_) => "read",
        None if b0_fail.contains(DOCTOR_UNAVAILABLE) => "unavailable",
        None => "legacy",
    };
    let items: Vec<Value> = new_fail
        .iter()
        .take(V4_ITEMS_MAX)
        .map(|n| {
            let before = b0_status.and_then(|m| m.get(*n)).map(|s| json!(s)).unwrap_or(Value::Null);
            let detail = post.read.as_ref().and_then(|r| r.detail.get(*n)).cloned().unwrap_or_default();
            json!({"name": n, "before": before, "detail": detail})
        })
        .collect();
    json!({
        "at": at, "txn": txn, "rollback": rollback, "resumed": resumed, "from_seq": from_seq, "to_seq": to_seq,
        "baseline": baseline, "post": if post.read.is_some() { "read" } else { "unavailable" },
        "new_fail": items, "omitted": new_fail.len().saturating_sub(V4_ITEMS_MAX),
    })
}

/// 기록 파일에 1건 더한 새 배열(순수): 같은 `(to_seq, rollback)` 건은 새 건으로 덮고 · 최근 10건 · 한 줄 JSON 128 KiB 를 넘으면 오래된 건부터
/// 버린다(최신 1건은 남긴다). 원본이 배열이 아니면 빈 배열에서 시작.
pub fn v4_merge(old: Option<Value>, entry: Value) -> Vec<Value> {
    let key = |v: &Value| (v["to_seq"].as_u64(), v["rollback"].as_bool());
    let mut rows: Vec<Value> = match old {
        Some(Value::Array(a)) => a.into_iter().filter(|v| v.is_object() && key(v) != key(&entry)).collect(),
        _ => Vec::new(),
    };
    rows.push(entry);
    let skip = rows.len().saturating_sub(V4_KEEP);
    rows.drain(..skip);
    while rows.len() > 1 && serde_json::to_vec(&rows).map(|b| b.len()).unwrap_or(usize::MAX) > V4_BYTES_MAX {
        rows.remove(0);
    }
    rows
}

/// 기록 구간 — 어떤 오류·패닉도 갱신 판정에 닿지 않는다(결과를 삼킨다 · Committed 상태 재검사에서 결정론 패닉이 반복되는 길 차단).
pub fn v4_guarded(f: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() {
        v4_stderr(format_args!("[update] V4 기록 중 패닉 — 기록만 건너뜀(판정 무관)"));
    }
}

/// V4 진단 1줄 — 표준 오류 쓰기 실패(읽는 쪽이 닫힌 파이프 = EPIPE 등)를 삼킨다. ★1.1.22 r1(TICKET=cysr-1122-v4 · codex 고칠 것 1 · 884 G1):
/// `eprintln!` 은 쓰기 실패에 패닉하고, 가드 자신의 진단 줄은 `catch_unwind` 밖이라 봉쇄를 뚫었다. 자동 경로(맥 러너·복구기 = /dev/null ·
/// 윈 작업 스케줄러 = 콘솔 없음)에선 이 줄이 보이지 않는다 — 정본 관측 = `doctor-v4.json`.
fn v4_stderr(args: std::fmt::Arguments) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{args}");
}

/// 갱신 폴더 `doctor-v4.json` 에 1건 기록 + 새 FAIL 이 있으면 표준 오류 1줄(실패는 1줄 알리고 넘어간다).
pub fn v4_record(update_dir: &Path, entry: Value) {
    #[cfg(test)]
    if tests::V4_RECORD_PANIC.with(|c| c.get()) {
        panic!("시험 주입: V4 기록 안 패닉");
    }
    let n = entry["new_fail"].as_array().map(|a| a.len()).unwrap_or(0) + entry["omitted"].as_u64().unwrap_or(0) as usize;
    if n > 0 {
        let names: Vec<&str> = entry["new_fail"].as_array().into_iter().flatten().filter_map(|x| x["name"].as_str()).collect();
        v4_stderr(format_args!("[update] V4 새 FAIL {n}건(기록만 · {}): {}", DOCTOR_V4_FILE, names.join(", ")));
    }
    let path = update_dir.join(DOCTOR_V4_FILE);
    let old = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let rows = v4_merge(old, entry);
    let r = serde_json::to_vec(&rows).map_err(|e| e.to_string()).and_then(|b| super::journal::durable_write(&path, &b));
    if let Err(e) = r {
        v4_stderr(format_args!("[update] {DOCTOR_V4_FILE} 기록 실패(판정 무관): {e}"));
    }
}

fn post_verdict(b0: &Baseline, post: &Post, exp: &Expect, rollback: bool) -> Step {
    let checks = verify::judge(b0, post, exp, rollback);
    if !verify::passed(&checks) {
        let bad: Vec<String> = checks.iter().filter(|c| !c.ok).map(|c| format!("{} {}", c.id, c.detail)).collect();
        let id = checks.iter().find(|c| !c.ok).map(|c| c.id).unwrap_or("V?");
        let code = if id == "V1" { ErrCode::BuildInfoMismatch } else { ErrCode::VerifyFailed };
        return Err(fail(code, id, bad.join(" · ")));
    }
    // V1~V7 실패 순위를 보존하되 옛 기준선과 관측이 둘 다 비어도 통과시키지 않는다. 새 내장 팩은 지문도 필수.
    if post.pack.version.is_empty() || (!rollback && post.pack.digest.is_empty()) {
        return Err(fail(ErrCode::VerifyFailed, "V9", "팩의 판과 지문을 확인할 수 없습니다"));
    }
    Ok(())
}

impl Ops for RealOps {
    fn os(&self) -> Os {
        self.env.os
    }

    fn fetch(&mut self, j: &mut Journal) -> Step {
        let a = self.asset()?.clone();
        self.s2_seq = Some(a.release_seq);
        // ★후속 2판 ⑫: 윈 설치판 롤백 자산(설치 링크가 못 챙긴 기기 = 종전엔 N7 영구 보류) — 데몬을 내리기 전(S2)에 보관소에서 받아 채운다.
        if self.env.os == Os::Win && !super::mutant("U2-S2FILL") {
            self.fill_rollback_assets(super::buildinfo::release_seq(), "S2")?;
        }
        let stage = self.stage_dir(j).ok_or_else(|| fail(ErrCode::DiskLow, "S2", "저널 원점 txn 없음"))?;
        super::ensure_private_dir(&stage).map_err(|e| fail(ErrCode::DiskLow, "S2", e))?;
        let name = if self.env.os == Os::Win { "setup.exe" } else { "asset.zip" };
        let dst = stage.join(name);
        let ok = super::snapshot::sha256_file(&dst).map(|(s, n)| s == a.sha256 && n == a.size).unwrap_or(false);
        if !ok {
            let got = super::net::fetch(&a.url, super::url::Hop::AssetFirst, a.size).map_err(|e| match e {
                super::net::NetErr::Refused(u) => fail(u.code, "S2", u.detail),
                super::net::NetErr::Unreachable(d) => fail(s2_net_code(&d), "S2", d),
            })?;
            if got.bytes.len() as u64 != a.size {
                return Err(fail(ErrCode::DlSizeMismatch, "S2", format!("{} ≠ {}", got.bytes.len(), a.size)));
            }
            let part = stage.join(format!("{name}.part"));
            super::journal::durable_write(&part, &got.bytes).map_err(|e| fail(ErrCode::DiskLow, "S2", e))?;
            let (s, _) = super::snapshot::sha256_file(&part).map_err(|e| fail(ErrCode::DlShaMismatch, "S2", e))?;
            if s != a.sha256 {
                let _ = std::fs::remove_file(&part);
                return Err(fail(ErrCode::DlShaMismatch, "S2", "sha256"));
            }
            std::fs::rename(&part, &dst).map_err(|e| fail(ErrCode::DiskLow, "S2", e.to_string()))?;
            let _ = super::journal::sync_dir(&stage);
        }
        match self.env.os {
            Os::Mac => {
                // ★2판(master#3f846d60 ②): 정식 경로가 링크·디렉터리 아님 = 여기(S2 · 아무것도 안 바꿈)서 보류 종결.
                super::mac::real_path(&self.env.canonical_app, "S2")?;
                let staged = super::mac::staged_path(&self.env.canonical_app, a.release_seq);
                if !staged.exists() {
                    let names = zip_names(&dst).map_err(|e| fail(ErrCode::ArchiveRefused, "S2", e))?;
                    super::mac::check_entry_names(&names).map_err(|e| fail(ErrCode::ArchiveRefused, "S2", e))?;
                    let tmp = stage.join("unpacked");
                    let _ = std::fs::remove_dir_all(&tmp);
                    let o = crate::hidden_command("/usr/bin/ditto").args(["-x", "-k"]).arg(&dst).arg(&tmp).output();
                    if !o.map(|o| o.status.success()).unwrap_or(false) {
                        return Err(fail(ErrCode::ArchiveRefused, "S2", "ditto 풀기 실패"));
                    }
                    super::mac::check_extracted_tree(&tmp, a.max_unpacked).map_err(|e| fail(ErrCode::ArchiveRefused, "S2", e))?;
                    let entries: Vec<PathBuf> = std::fs::read_dir(&tmp).map_err(|e| fail(ErrCode::ArchiveRefused, "S2", e.to_string()))?.filter_map(|e| e.ok()).map(|e| e.path()).collect();
                    let app = super::macupdate::sole_app_bundle(&entries).map_err(|e| fail(ErrCode::ArchiveRefused, "S2", e.to_string()))?;
                    let _ = crate::hidden_command("/usr/bin/xattr").arg("-cr").arg(&app).output();
                    std::fs::rename(&app, &staged).map_err(|e| fail(ErrCode::MacAppsNotWritable, "S2", e.to_string()))?;
                }
                super::mac::verify_bundle(&staged, a.cdhash.as_deref().unwrap_or(""), &self.expect_new()?).map_err(no_child_text)?;
                // stage 새 바이너리의 pack-plan 게이트(사전 판정 · §3-6 S2)
                let o = self.child(&staged.join("Contents/MacOS/cys"), &PACK_PLAN_GATE_ARGS)?;
                // ★1.1.23 ③: rc 4(자동 허용 밖 = 사람 몫) = update.pack_plan_human · 그 밖 실패 = 종전 BuildInfoMismatch · 사유에 rc·출력 앞 200자.
                s2_pack_plan_verdict(o.status.code())?;
                j.stage_path = staged.to_string_lossy().to_string();
                j.stage_tree_sha256 = tree_sha(&staged).map_err(|e| fail(ErrCode::ArchiveRefused, "S2", e))?;
            }
            Os::Win => {
                let bytes = std::fs::read(&dst).map_err(|e| fail(ErrCode::DlShaMismatch, "S2", e.to_string()))?;
                if !bytes.starts_with(b"MZ") {
                    return Err(fail(ErrCode::ArchiveRefused, "S2", "실행 파일 아님"));
                }
                let sig_url = a.a2_sig_url.clone().ok_or_else(|| fail(ErrCode::WinA2SigBad, "S2", "a2_sig_url 없음"))?;
                let sig = self.fetch_a2_sig(&sig_url).map_err(|_| fail(ErrCode::WinA2SigBad, "S2", "서명 미도달"))?;
                let kr = super::keys::UpdateKeyring::embedded().map_err(|e| fail(ErrCode::WinA2SigBad, "S2", e))?;
                let now = super::clock::wall_now();
                let ok = kr.verify_any(super::keys::Purpose::WinAsset, &bytes, &sig, now).is_ok();
                if !ok {
                    return Err(fail(ErrCode::WinA2SigBad, "S2", "A2 서명 불일치"));
                }
                // ★2판 C11: 서명도 stage 에 둔다(S11 이 installers/<seq>/ 로 함께 보존 · 쓸 때마다 재검증)
                super::journal::durable_write(&stage.join(SETUP_SIG), &sig).map_err(|e| fail(ErrCode::DiskLow, "S2", e))?;
                let pm = a.payload_manifest.clone().ok_or_else(|| fail(ErrCode::WinPayloadMismatch, "S2", "payload_manifest 없음"))?;
                j.payload_manifest_sha256 = super::payload::manifest_sha256(&pm);
                j.stage_path = dst.to_string_lossy().to_string();
                j.stage_tree_sha256 = a.sha256.clone();
            }
        }
        j.release_seq = a.release_seq;
        j.from_release_seq = super::buildinfo::release_seq();
        j.target = a.target.clone();
        Ok(())
    }

    fn quiesce(&mut self, _j: &Journal) -> Step {
        let v = (self.env.rpc)("update.quiesce", json!({"txn": self.token, "ttl_secs": super::quiesce::DEFAULT_TTL_SECS}))
            .map_err(|e| fail(ErrCode::RotateFailed, "S3", e))?;
        let t = serde_json::from_value::<super::quiesce::Token>(v).map_err(|e| fail(ErrCode::RotateFailed, "S3", e.to_string()))?;
        // S7 은 `--skip-drain` 이다 — S4 뒤에 생긴 좌석은 저장 지시를 받은 적이 없으므로 이번 갱신을 접는다.
        let q0 = self.q0.as_ref().ok_or_else(|| fail(ErrCode::RotateFailed, "S3", "S4 좌석 기록 없음"))?;
        let late = super::quiesce::new_seats(q0, &t);
        if !late.is_empty() {
            return Err(fail(ErrCode::RotateFailed, "S3", format!("저장 뒤 새 좌석 {late:?}")));
        }
        self.q1 = Some(self.settled_token(t)?);
        Ok(())
    }

    fn drain(&mut self, _j: &Journal) -> Step {
        self.q0 = Some(self.token_now()?);
        let o = self.child(&self.env.old_cys, &["drain", "--verify", "--timeout", "60"])?;
        let v: Value = serde_json::from_slice(&o.stdout).map_err(|_| fail(ErrCode::RotateFailed, "S4", "drain 결과 없음"))?;
        if v["total"].as_u64() == Some(0) || v["all_saved"].as_bool() == Some(true) {
            Ok(())
        } else {
            Err(fail(ErrCode::RotateFailed, "S4", "all_saved 아님"))
        }
    }

    fn recheck(&mut self, _j: &Journal) -> Step {
        std::thread::sleep(std::time::Duration::from_secs(self.env.settle_secs));
        let t2 = self.token_now()?;
        let t1 = self.q1.clone().ok_or_else(|| fail(ErrCode::RotateFailed, "S5", "S3 토큰 없음"))?;
        let why = super::quiesce::recheck_diff(&t1, &t2);
        if why.is_empty() {
            // ★1.1.22(TICKET=cysr-1122-gates-1202 · 안 A · master#b508beae): S3 정비 모드로 스케줄러가 언 **뒤** 지금 도는 일정 명령 0 확인 —
            //   관문(run_check)~S3 사이에 뜬 명령도 여기서 잡는다. S8b 는 데몬이 S7 에서 이미 멈춰 물을 수 없다. 모름 = 실패(일시 · 백오프).
            // ★깃발 꺼짐 = 묻지 않음(1.1.21 S5 = 토큰 비교만 · 꺼짐 데몬·옛 데몬은 칸이 없어 늘 「모름」 이었다 · 설계 §13-9). 뮤턴트 G30 = 깃발 무시.
            if self.n4_relax || super::mutant("G30") {
                s5_schedule_idle((self.env.rpc)("schedule.status", json!({}))).map_err(|e| fail(ErrCode::RotateFailed, "S5", e))?;
            }
            self.q1 = Some(t2);
            Ok(())
        } else {
            Err(fail(ErrCode::RotateFailed, "S5", why.join(" · ")))
        }
    }

    fn baseline(&mut self, j: &Journal) -> Step {
        let seats = self.seats()?;
        let dobs = self.doctor_obs(&self.env.old_cys.clone());
        let b = Baseline {
            seats,
            doctor_fail: dobs.fail,
            doctor_status: dobs.read.map(|r| r.status),
            user: verify::collect_user_tree(&self.env.cys_root).map_err(|e| fail(ErrCode::VerifyFailed, "S5b", e))?,
            features: super::buildinfo::FEATURES.iter().map(|s| s.to_string()).collect(),
            hold_seq: super::hold::last_seq_readonly(&self.env.update_dir).unwrap_or(0),
            pack: self.pack_id().ok_or_else(|| fail(ErrCode::VerifyFailed, "S5b", "교체 전 팩 정보를 읽을 수 없습니다"))?,
            platform_mark: self.platform_mark()?.to_string(),
        };
        // ★4판 N3′: 이번 시도 기록(S1 에 이 txn 으로 생김)에 더한다 — 통째 덮기 = 계보·스냅샷 자리 유실
        super::runner::attempt_set_baseline(&self.env.update_dir, &j.txn_id, json!(b)).map_err(|e| fail(ErrCode::DiskLow, "S5b", e))?;
        self.b0 = Some(b);
        Ok(())
    }

    fn confirm(&mut self, j: &Journal) -> Step {
        reconfirm(&self.env.update_dir, &self.env.channel, &self.cand)?;
        if self.env.os == Os::Mac {
            // ★T6b(TICKET=cysr-1116-seatkeep-1119 · T6-DESIGN 2-2): 옛 데몬을 내리기 **전**(S6 · 아무것도 안 바꾼 단계)에 새 판이 산 seatkeep 을
            //   입양할 수 있나 — 막히면 S6 실패 = 보류(정비 모드 해제 · 스테이지 삭제 · **데몬 무접촉**). S7 에 두면 런너가 옛 데몬을 재기동한다
            //   (독립 검증 skt6 주요 2). 입양 노브 끔 데몬 = 점검 없음(종전).
            self.seat_adopt_precheck(j)?;
        }
        // ★1.1.22 R3-4(master#fd24a1fe): S7 직전 정비 모드 임대 갱신 — S3 의 임대(TTL 900초)가 S5 뒤 기준선·재확인 동안 끝나 스스로 풀렸으면
        //   틱이 다시 쐈을 수 있다(S5 의 「0」 이 낡음). 같은 세대로 아직 쥐고 있을 때만 기한을 다시 잡고 넘어간다 · 잃음 = S6 실패 = 보류
        //   (아무것도 안 바꾼 단계 · 데몬 무접촉). 갱신 뒤 S7 까지 = 저널 기록뿐(ms).
        self.lease_renew()
    }


    fn stop(&mut self, _j: &Journal) -> Step {
        if self.env.os == Os::Win {
            // S7~S9b 동안 Global\cys-installer 를 쥔다(옛 설치기 ⓪ = exit 5 · 우리 1.1.8+ 설치기는 ⓪-a 토큰으로 위임 수용)
            super::win_install::hold_installer_mutex().map_err(|e| fail(ErrCode::WinLaunchBlocked, "S7", e))?;
        }
        self.rotate(&self.env.old_cys.clone(), true)
    }

    fn snapshot(&mut self, j: &mut Journal) -> Step {
        if !super::journal::valid_txn(&j.txn_id) {
            return Err(fail(ErrCode::DiskLow, "S8", "스냅샷 자리 토큰 형식 밖"));
        }
        let root = super::snapshot::backup_root(&self.env.update_dir).join(super::snapshot::snapshot_name(j.from_release_seq, &j.txn_id));
        let mut shas = Vec::new();
        for (name, src) in self.snapshot_roots() {
            let dst = root.join(name);
            let sha = if dst.join(super::snapshot::MANIFEST_FILE).exists() {
                super::snapshot::verify(&dst)
            } else if name == "cys" {
                super::snapshot::take(&src, &dst, &RealOps::cys_filter)
            } else {
                let f = self.state_filter();
                super::snapshot::take(&src, &dst, &f)
            }
            .map_err(|e| fail(ErrCode::DiskLow, "S8", e))?;
            shas.push(format!("{name}:{sha}"));
        }
        if self.env.os == Os::Win {
            // 롤백 자산(N7 · §3-7 ②): 설치판 본문·설치기가 installers\<seq>\ 에 있어야 한다 — ★2판 C10: 그 자리에서 U 본문 서명·설치기
            //   sha256·A2 서명을 다시 검증한 것만(현장 해시를 신뢰하지 않는다).
            let dir = self.installers_dir(j.from_release_seq);
            let inst = dir.join(SETUP);
            // ★후속 2판 ⑫: S2 뒤 사라졌거나 망가졌으면 1회 다시 받는다(그래도 실패 = 사유 있는 되감기)
            if verify_installer_dir(&dir, j.from_release_seq, true).is_err() {
                self.fill_rollback_assets(j.from_release_seq, "S8")?;
            }
            let v = verify_installer_dir(&dir, j.from_release_seq, true).map_err(|e| fail(ErrCode::NoRollbackAsset, "S8", format!("설치판 롤백 자산: {e}")))?;
            let sha = v.setup_sha256.unwrap_or_default();
            j.prev_installer = Some(PrevInstaller { path: inst.to_string_lossy().to_string(), sha256: sha, release_seq: j.from_release_seq });
        }
        j.snapshot_dir = root.to_string_lossy().to_string();
        j.snapshot_manifest_sha256 = shas.join(",");
        // N7 「직전 실측 백업량」(MA3) — 다음 틱의 공간식 재료.
        let bytes: u64 = ["state", "cys"]
            .iter()
            .filter_map(|n| std::fs::read_to_string(root.join(n).join(super::snapshot::MANIFEST_FILE)).ok())
            .filter_map(|t| super::snapshot::parse_manifest(&t).ok())
            .map(|m| m.values().map(|e| e.size).sum::<u64>())
            .sum();
        let _ = super::notify::update_state(&self.env.update_dir, |m| {
            m.insert("last_backup_bytes".into(), json!(bytes));
        });
        Ok(())
    }

    fn commit_check(&mut self, j: &Journal) -> Step {
        reconfirm(&self.env.update_dir, &self.env.channel, &self.cand)?;
        if let Some(t1) = self.q1.clone() {
            // 데몬은 섰다 — 세대 토큰은 S5 에서 확정 · 보류 로그 증가만 다시 본다(정지 뒤 보류 = 0 이어야 함)
            let now = super::hold::last_seq_readonly(&self.env.update_dir).unwrap_or(u64::MAX);
            if now > t1.hold_seq {
                return Err(fail(ErrCode::RotateFailed, "S8b", "보류 로그 증가"));
            }
        }
        if self.env.os == Os::Mac {
            let now = tree_sha(Path::new(&j.stage_path)).map_err(|e| fail(ErrCode::ArchiveRefused, "S8b", e))?;
            if now != j.stage_tree_sha256 {
                return Err(fail(ErrCode::ArchiveRefused, "S8b", "stage 트리 바뀜"));
            }
        }
        Ok(())
    }

    fn canonical(&mut self, _j: &Journal) -> Canon {
        #[cfg(test)]
        if let Some(c) = self.canon_override {
            return c;
        }
        let (Ok(new), old) = (self.expect_new(), self.expect_old()) else { return Canon::Unknown };
        match self.env.os {
            // ★3판(Fable 2R m2): 번들 바이너리(build-info) 실행 전 서명·DR 핀 — 실패 = 판독 불가
            Os::Mac => {
                if super::mac::verify_signature_pin(&self.env.canonical_app).is_err() {
                    return Canon::Unknown;
                }
                super::mac::judge_canonical(super::mac::bundle_ident(&self.env.canonical_app).as_ref(), &new, &old)
            }
            Os::Win => {
                let pm = self.asset().ok().and_then(|a| a.payload_manifest.clone()).unwrap_or_default();
                if !pm.is_empty() && super::payload::verify_install(&self.env.install_dir, &pm, None).ok() {
                    Canon::New
                } else {
                    Canon::Old
                }
            }
        }
    }

    fn swap(&mut self, j: &mut Journal) -> Step {
        if self.env.dry_run {
            return Err(fail(ErrCode::RotateFailed, "S9", "CYS_UPDATE_DRY_RUN — 교체 0"));
        }
        match self.env.os {
            Os::Mac => {
                let staged = PathBuf::from(&j.stage_path);
                let from = j.from_release_seq;
                let mut prev = None;
                super::mac::swap_forward(&self.env.canonical_app, &staged, from, &mut |p, renamed| {
                    prev = Some((p.to_path_buf(), renamed));
                    Ok(())
                })?;
                let old = self.expect_old();
                if let Some((p, renamed)) = prev {
                    j.prev_bundle = Some(super::journal::PrevBundle { path: p.to_string_lossy().to_string(), build_id: old.build_id, file_id: String::new(), renamed });
                }
                Ok(())
            }
            Os::Win => super::win_install::run_installer(Path::new(&j.stage_path), &self.env.install_dir, &self.token, &j.stage_tree_sha256),
        }
    }

    fn payload_ok(&mut self, j: &Journal) -> Step {
        let a = self.asset()?.clone();
        let pm = a.payload_manifest.clone().unwrap_or_default();
        let old = load_installer_manifest(&self.installers_dir(j.from_release_seq));
        let check = |dir: &Path| super::payload::verify_install(dir, &pm, old.as_deref());
        let mut r = check(&self.env.install_dir);
        if !r.stale_old_only.is_empty() {
            if let Some(old) = old.as_deref() {
                super::payload::delete_old_only(&self.env.install_dir, old, &pm).map_err(|e| fail(ErrCode::WinPayloadMismatch, "S9b", e))?;
            }
            r = check(&self.env.install_dir);
        }
        if !r.ok() {
            // 같은 설치기 **1회** 재실행 → 다시 대조(폭주 방지 — 재시도 상한 1)
            // ★후속 3판(Opus 2R M1 · agy 1R a4 잔여): 재실행 전 stage 설치기를 해시만이 아니라 후보 행(sha256)·A2 서명으로 다시 본다
            //   — 재구성으로 온 저널은 사본 값이 닻이라, 바이트가 바뀐 설치기는 여기서 실행 0.
            self.verify_stage_installer(j)?;
            super::win_install::run_installer(Path::new(&j.stage_path), &self.env.install_dir, &self.token, &j.stage_tree_sha256)?;
            r = check(&self.env.install_dir);
            if !r.ok() {
                return Err(fail(ErrCode::WinPayloadMismatch, "S9b", format!("{} 누락 {} 불일치 {} 구판 잔존", r.missing.len(), r.mismatched.len(), r.stale_old_only.len())));
            }
        }
        match super::mac::bundle_ident_exe(&self.new_cys()) {
            Some(i) if i == self.expect_new()? => {}
            Some(_) | None => return Err(fail(ErrCode::BuildInfoMismatch, "S9b", "build-info 불일치")),
        }
        let o = self.child(&self.new_cys(), &PACK_PLAN_GATE_ARGS)?;
        if !o.status.success() {
            // ★1.1.30(TICKET=cysr1130-vendcore-1230 N2 ㉯) 까닭을 S2 와 같은 낱말로 적는다(rc 4 = 사용자가 고친 파일과 겹침) — 종전엔 「build-info 불일치」 로
            //   묶여 앱이 왜 못 받는지 말할 수 없었다. 윈도우는 이미 설치했다가 되돌린 뒤라 **다시 시도하지 않는 것은 그대로**다(아래 `record` 의 force_permanent).
            let code = if o.status.code() == Some(PACK_PLAN_RC_HUMAN) { ErrCode::PackPlanHuman } else { ErrCode::BuildInfoMismatch };
            return Err(fail(code, "S9b", "pack-plan 게이트"));
        }
        Ok(())
    }

    fn start_new(&mut self, _j: &Journal) -> Step {
        super::win_install::release_installer_mutex(); // S9b 끝 = 뮤텍스 놓음(§3-7 ⑦)
        // ★1.1.16 ⑤(TICKET=cysr-1116-debt-d-1119): 교체 직후 · 새 데몬 기동 전 — 새 cys·cysd·cysr 첫 실행(OS 검사)을 여기서 떠안는다(실패 무시 · 로그 1줄).
        //   맥만 — 윈 교체(S9)는 NSIS 설치기 실행이고 그 POSTINSTALL 이 이미 `cys daemon prime` 1회를 돈다(두 번 돌지 않는다).
        if let (Os::Mac, Some(dir)) = (self.env.os, self.new_cys().parent()) {
            // 맥 cysr = 서명된 새 번들 안의 별칭(cys 를 가리키는 심링크) — 배치는 번들 교체가 증명 · 같은 바이트는 prime 이 다시 확인.
            eprintln!("[update] {}", super::prime::prime_log_line(&super::prime::prime_binaries(dir, true)));
        }
        self.rotate(&self.new_cys(), false)
    }

    fn post_verify(&mut self, j: &Journal, rollback: bool) -> Step {
        #[cfg(test)]
        if self.verify_ok && !rollback {
            return Ok(());
        }
        let resumed = self.b0.is_none();
        let b0 = match &self.b0 {
            Some(b) => b.clone(),
            None => {
                // ★후속 2판(codex 1R #8 · agy 1R #6): 기준선 원천 = 이 저널 계보의 종결 안 된 시도 기록뿐(원시 JSON 읽기 폐기)
                let a = if super::mutant("U2-PVATTEMPT") {
                    super::quiesce::read_json::<Attempt>(&self.env.update_dir, super::runner::ATTEMPT_FILE)
                } else {
                    attempt_for(&self.env.update_dir, &j.txn_id)
                };
                let v = a.and_then(|a| a.baseline).ok_or_else(|| fail(ErrCode::VerifyFailed, "V0", "기준선 없음(이 시도 계보 · 종결 안 됨)"))?;
                serde_json::from_value(v).map_err(|e| fail(ErrCode::VerifyFailed, "V0", e.to_string()))?
            }
        };
        let (exe, exp) = if rollback {
            let o = self.expect_old();
            (
                self.env.old_cys.clone(),
                Expect { release_seq: o.release_seq, build_id: o.build_id, target: o.target, platform_mark: b0.platform_mark.clone(), ..Default::default() },
            )
        } else {
            let a = self.asset()?;
            let bp = a.bundled_pack.as_ref().map(|p| PackId { version: p.version.clone(), digest: p.digest.clone() }).unwrap_or_default();
            // ★2판 C9: 기판 표지 기대 = 본문 행(맥 cdhash · 윈 페이로드 매니페스트의 cys.exe sha256)
            let mark = match self.env.os {
                Os::Mac => a.cdhash.clone().unwrap_or_default(),
                Os::Win => a
                    .payload_manifest
                    .as_ref()
                    .and_then(|m| m.iter().find(|e| super::payload::norm(&e.path) == "cys.exe").map(|e| e.sha256.clone()))
                    .unwrap_or_default(),
            };
            (
                self.new_cys(),
                Expect { release_seq: a.release_seq, build_id: a.build_id.clone(), target: a.target.clone(), bundled_pack: bp, platform_mark: mark, ..Default::default() },
            )
        };
        // 좌석이 다 서고 나서 잰다(기다리는 동안 나머지 관측이 낡지 않게).
        let seats = self.settled_seats(&b0)?;
        // ★2판(codex 1R C9): 아래 칸은 전부 **독립 관측**이다 — 상수·기준선 복사·기대값 복사 0. 관측 실패는 그 V 의 실패로 닫힌다.
        let bi = self.child(&exe, &["build-info", "--json"]).ok().filter(|o| o.status.success()).and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok());
        let ident = super::mac::Ident {
            release_seq: bi.as_ref().and_then(|v| v["release_seq"].as_u64()).unwrap_or(0),
            build_id: bi.as_ref().and_then(|v| v["build_id"].as_str()).unwrap_or("").to_string(),
            target: bi.as_ref().and_then(|v| v["target"].as_str()).unwrap_or("").to_string(),
        };
        let features: std::collections::BTreeSet<String> = bi
            .as_ref()
            .and_then(|v| v["features"].as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let platform_mark = self.platform_mark().map(|m| m.to_string()).unwrap_or_else(|f| format!("관측 실패: {}", f.detail));
        let hold_now = super::hold::last_seq_readonly(&self.env.update_dir);
        let delivered = std::fs::read(self.env.update_dir.join(super::quiesce::INGESTED_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v["delivered_hold_seq"].as_u64())
            .unwrap_or(0);
        let identify = (self.env.rpc)("system.identify", json!({})).unwrap_or(Value::Null);
        let mut ping = 0;
        for _ in 0..3 {
            if (self.env.rpc)("system.ping", json!({})).is_ok() {
                ping += 1;
            }
        }
        // ★1.1.21 V4 기록만(TICKET=cysr-1121-v4): 사후 doctor 를 잰 **바로 그 자리**에서 기록한다 — 뒤의 V5 수집 실패·commit 실패·죽음에도
        //   관측이 남는다 · 기록은 판정에 닿지 않는다(`v4_guarded`).
        let dobs = self.doctor_obs(&exe);
        {
            let (dir, txn, b0_fail, b0_status, obs, to_seq) =
                (self.env.update_dir.clone(), j.txn_id.clone(), b0.doctor_fail.clone(), b0.doctor_status.clone(), dobs.clone(), exp.release_seq);
            v4_guarded(move || {
                let e = v4_entry(super::clock::wall_now(), &txn, rollback, resumed, super::buildinfo::release_seq(), to_seq, &b0_fail, b0_status.as_ref(), &obs);
                v4_record(&dir, e);
            });
        }
        let post = Post {
            release_seq: ident.release_seq,
            build_id: ident.build_id.clone(),
            target: ident.target.clone(),
            // 데몬이 build_id 를 말하지 않으면 빈 값(설치본 값으로 메우지 않는다 → V1 불일치)
            daemon_build_id: identify["build_id"].as_str().unwrap_or("").to_string(),
            platform_mark,
            ping_ok_streak: ping,
            cysd_procs: hq_daemon_count(&identify),
            seats,
            drain_seats: None,
            restore_rc: self.last_rotate_rc.unwrap_or(-1),
            doctor_fail: dobs.fail,
            user: verify::collect_user_tree(&self.env.cys_root).map_err(|e| fail(ErrCode::VerifyFailed, "V5", e))?,
            forbidden_jobs: self.forbidden_jobs(),
            features,
            merge_pending_new: vec![],
            pack: self.pack_id().unwrap_or_default(),
            hold_last_seq: hold_now.unwrap_or(0),
            hold_delivered_seq: delivered,
            // 보류 로그 판독 불가 = 관측 실패 = 사라짐 1 이상으로 닫음 · 판독됨 = 기준선보다 줄어든 seq 수(seq 단조라 줄 소실 = 후퇴)
            hold_lost: hold_now.map(|n| b0.hold_seq.saturating_sub(n)).unwrap_or(1),
        };
        post_verdict(&b0, &post, &exp, rollback)
    }

    fn commit(&mut self, j: &Journal) -> Step {
        // ★2판(codex 1R C11): DONE 의 필수 선행 = ① 새 판 서명 본문(+윈 설치기·A2 서명)을 installers/<seq>/ 에 원자 보존·재검증
        //   ② 수용 기록(feed_rev·봉투 sha256·signed_at · 설치 seq = 새 판) durable 쓰기. 실패 = Err(호출자가 롤백) · stage 는 그 뒤에 지운다.
        self.accept_release(j)?;
        self.remove_stage(j);
        let names: Vec<String> = std::fs::read_dir(super::snapshot::backup_root(&self.env.update_dir))
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        // 이번 시도의 스냅샷 = 저널 칸 그대로(토큰으로 이름을 다시 만들지 않는다 — 인수 뒤 토큰은 S8 의 것이 아니다)
        let fresh = Path::new(&j.snapshot_dir).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let never: std::collections::BTreeSet<String> = [fresh.clone()].into();
        for n in super::snapshot::prune_plan(&names, 2, true, &never) {
            let br = super::snapshot::backup_root(&self.env.update_dir);
            let _ = super::snapshot::remove_dir_within(&br, &br.join(n));
        }
        if self.env.os == Os::Mac {
            if let Some(pb) = &j.prev_bundle {
                // 세대 2: 옛 번들은 다음 성공 갱신 때 지운다(지금 것은 롤백 근거) — 이번 것은 남긴다.
                let _ = pb;
            }
        }
        Ok(())
    }

    fn release(&mut self, j: &Journal) {
        super::win_install::release_installer_mutex();
        let _ = (self.env.rpc)("update.release", json!({"txn": self.token}));
        self.remove_stage(j);
        if self.env.os == Os::Mac {
            let _ = std::fs::remove_dir_all(super::mac::staged_path(&self.env.canonical_app, self.body_seq(j)));
        }
    }

    fn start_old(&mut self, _j: &Journal) -> Step {
        // ★후속 2판: 새 판 재구성은 S7 행으로 오지 않는다(S9 행 · 아래 reconstruct) — 「옛」 = 언제나 옛 판(1판 n11 의 표지 갈래 폐기).
        let exe = match self.env.os {
            Os::Mac => self.env.canonical_app.join("Contents/MacOS/cys"),
            Os::Win => self.env.old_cys.clone(),
        };
        self.rotate(&exe, false)
    }

    fn rb_prepare(&mut self, j: &Journal) -> Step {
        // ★codex skt6a-r1 #1(blocking): 되감기 전제를 데몬을 멈추고 seatkeep 을 끝내기 **전에** 모두 본다 — 뒤에서 실패하면 데몬 0 · 좌석 소실
        //   (되돌릴 수 없음). 스냅숏 검증은 백업 사본만 읽는다(데몬·라이브 상태 무관) · 옛 판 입양 앎 판정도 무접촉.
        let root = PathBuf::from(&j.snapshot_dir);
        for (name, _) in self.snapshot_roots() {
            let got = super::snapshot::verify(&root.join(name)).map_err(|e| fail(ErrCode::RollbackBlocked, "RB_PREPARED", e))?;
            // ★2판(codex 1R C6): 저널이 S8 에 고정한 뿌리별 매니페스트 sha256 과 상수시간 비교(사본+매니페스트를 함께 바꾼 백업 거부).
            let want = journal_snapshot_sha(j, name).ok_or_else(|| fail(ErrCode::RollbackBlocked, "RB_PREPARED", format!("저널에 {name} 매니페스트 sha 없음")))?;
            if !super::snapshot::digest_eq(&got, &want) {
                return Err(fail(ErrCode::RollbackBlocked, "RB_PREPARED", format!("{name} 매니페스트 sha256 ≠ 저널 고정값")));
            }
        }
        // ★T6b(T6-DESIGN 2-4): 되돌아갈 옛 판이 입양을 모르면 멈춘 뒤 지금 판 cysd 로 산 seatkeep 을 먼저 끝낸다(옛 판 = 고아·작성자 둘 방지).
        let end_needed = self.env.os == Os::Mac && self.old_unaware_for_rollback(j);
        let _ = self.child(&self.new_cys(), &["drain", "--verify", "--timeout", "60"]);
        // ★1.1.25(TICKET=cysr-1125-daemon-stop-1223): 멈춤 실패를 버리지 않는다 — 산 데몬 밑에서 번들과 상태를 갈아 끼우게 된다.
        //   새 판이 아예 안 돌아 되감는 중이면 러너 사본(옛 cys)이 멈춘다.
        let runs = self.child(&self.new_cys(), &["--version"]).is_ok_and(|o| o.status.success());
        let stopper = if runs { self.new_cys() } else { self.env.old_cys.clone() };
        if let Err(f) = self.rotate(&stopper, true) {
            return Err(self.refuse_rollback(&format!("데몬이 멈춘 것을 확인하지 못함({})", f.detail)));
        }
        if end_needed {
            if let Err(why) = self.end_keepers_confirmed() {
                // ★codex skt6a-r1 #2: 끝남을 확인 못 하면 입양 모르는 옛 판으로 되감지 않는다(살아남은 seatkeep = 고아 · phoenix 복원과 작성자 둘).
                return Err(self.refuse_rollback(&format!("seatkeep 관리용 종료 확인 불가({why})")));
            }
        }
        Ok(())
    }

    fn rb_swap(&mut self, j: &Journal) -> Step {
        let found = self.canonical(j);
        match self.env.os {
            Os::Mac => {
                // ★2판(codex 1R C7): 정식 자리 = 옛 판이면 prev_bundle 없이 즉시 끝(kill@S9:after · 교환 전 죽음). 새 판이면 옛 번들을
                //   교환 전에 정해진 후보(저널 기록 · old 자리 · stage 자리) 중 신원이 옛 판과 같은 **유일한** 것으로 찾는다.
                if found == Canon::Old {
                    return Ok(());
                }
                let recorded = j.prev_bundle.as_ref().map(|p| PathBuf::from(&p.path));
                let cands: Vec<(PathBuf, Option<super::mac::Ident>)> =
                    super::mac::prev_candidates(&self.env.canonical_app, Path::new(&j.stage_path), j.from_release_seq, recorded.as_deref())
                        .into_iter()
                        .map(|c| {
                            // ★3판 m2: 서명·DR 핀 실패 후보 = 실행하지 않고 판독 불가(후보 제외와 같음)
                            let id = if super::mac::verify_signature_pin(&c).is_ok() { super::mac::bundle_ident(&c) } else { None };
                            (c, id)
                        })
                        .collect();
                let prev = super::mac::pick_unique_old(&cands, &self.expect_old())
                    .ok_or_else(|| fail(ErrCode::RecoverAnomaly, "RB_SWAPPED", format!("옛 번들 후보 판정 불가({}개)", cands.len())))?;
                super::mac::rb_swap(&self.env.canonical_app, &prev, found)
            }
            Os::Win => {
                if found == Canon::Old && self.old_payload_ok(j) {
                    return Ok(());
                }
                let pi = j.prev_installer.as_ref().ok_or_else(|| fail(ErrCode::NoRollbackAsset, "RB_SWAPPED", "설치판 설치기 기록 없음"))?;
                // ★2판 C10: 실행 직전 재검증(본문 서명·설치기 sha256·A2) — 저널 sha 와도 같아야 한다(실행은 그 sha 로 쥔 핸들).
                // ★후속 3판(Opus 2R m7): S8 뒤 사라졌거나 망가졌으면(백신 격리 등) 보관소에서 1회 다시 받는다(§3-7 ② 를 롤백에도 · 멱등) —
                //   받기 실패는 1줄만 남기고 아래 재검증이 판정한다(롤백 자체를 받기로 막지 않는다).
                if verify_installer_dir(&self.installers_dir(j.from_release_seq), j.from_release_seq, true).is_err() && !super::mutant("U2-RBFILL") {
                    if let Err(f) = self.fill_rollback_assets(j.from_release_seq, "RB_SWAPPED") {
                        eprintln!("[update] 롤백 자산 재받기 실패: {}", f.detail);
                    }
                }
                let v = verify_installer_dir(&self.installers_dir(j.from_release_seq), j.from_release_seq, true)
                    .map_err(|e| fail(ErrCode::NoRollbackAsset, "RB_SWAPPED", format!("설치판 롤백 자산: {e}")))?;
                if v.setup_sha256.as_deref() != Some(pi.sha256.as_str()) {
                    return Err(fail(ErrCode::NoRollbackAsset, "RB_SWAPPED", "설치판 설치기 sha256 ≠ 저널"));
                }
                super::win_install::run_installer(Path::new(&pi.path), &self.env.install_dir, &self.token, &pi.sha256)?;
                let newer = self.asset()?.payload_manifest.clone().unwrap_or_default();
                if let Some(older) = load_installer_manifest(&self.installers_dir(j.from_release_seq)) {
                    super::payload::delete_old_only(&self.env.install_dir, &newer, &older).map_err(|e| fail(ErrCode::RollbackFailed, "RB_SWAPPED", e))?;
                }
                if self.old_payload_ok(j) {
                    Ok(())
                } else {
                    Err(fail(ErrCode::RollbackFailed, "RB_SWAPPED", "옛 매니페스트 전수 불일치"))
                }
            }
        }
    }

    fn rb_restore(&mut self, j: &Journal) -> Step {
        let root = PathBuf::from(&j.snapshot_dir);
        let want_st = journal_snapshot_sha(j, "state");
        let want_cy = journal_snapshot_sha(j, "cys");
        if want_st.is_none() || want_cy.is_none() {
            return Err(fail(ErrCode::RollbackBlocked, "RB_RESTORED", "저널 매니페스트 sha 없음"));
        }
        self.restore_trees(&root, "RB_RESTORED", &j.txn_id, want_st.as_deref(), want_cy.as_deref())
    }

    fn pack_available(&mut self) -> Result<bool, Fail> {
        let exe = self.env.old_cys.clone();
        // ★5판(codex 4R M4/M6-원격): 자동 허용 판정 = `pack-update` 가 검증·전개한 **원격 꾸러미**의 계획(아래 dry-run 안 · 위임 토큰이면).
        //   4판의 `pack-plan --auto` 는 실행 바이너리의 내장 팩을 봐서 원격 heal/merge3/.new 를 못 막았다 — 팩 단독 경로에서는 부르지 않는다
        //   (본체 교체의 S2·S9b 는 새 판 내장 팩이 곧 적용 대상이라 그대로 `pack-plan --auto`).
        // ★4판(Fable 3R M7): pack-update 가 매니페스트(+서명)만 먼저 받아 판 비교 — 이미 최신이면 꾸러미 내려받기 0 · 자동 경로(--txn)
        //   = D23 하한(빈 min_binary 거부)도 그 안에서.
        let url = pack_manifest_url();
        let o = self.child(&exe, &["pack-update", "--dry-run", "--manifest-url", &url])?;
        let out = String::from_utf8_lossy(&o.stdout).to_string();
        // ★5판(codex 4R M4/M6-원격): 원격 꾸러미 계획이 자동 허용 밖 = 보류(사유 그대로)
        if let Some(why) = pack_auto_hold_word(&String::from_utf8_lossy(&o.stderr)) {
            return Err(fail(ErrCode::BuildInfoMismatch, "PACK", why));
        }
        let r = parse_pack_dry_run(o.status.success(), &out, &String::from_utf8_lossy(&o.stderr))
            .ok_or_else(|| fail(ErrCode::RotateFailed, "PACK", format!("pack-update --dry-run rc {:?}", o.status.code())))?;
        self.pack_to = parse_pack_version(&out);
        Ok(r)
    }

    fn pack_prepare(&mut self, j: &mut Journal) -> Step {
        // ★5판(codex 4R MINOR 6 · Fable M6): 팩 공간 사실 — dry-run 이 전개한 원격 꾸러미 크기로 판정(매니페스트엔 크기 칸이 없다).
        let unpacked = super::snapshot::estimate(&self.env.cys_root.join(".pack-staging"), &|_| true).unwrap_or(0);
        let user = super::snapshot::estimate(&self.env.cys_root, &user_snapshot_filter(&self.env.cys_root)).unwrap_or(0);
        pack_space_verdict(super::snapshot::free_space(&self.env.cys_root), unpacked, user).map_err(|e| fail(ErrCode::DiskLow, "PACK", e))?;
        // ★5판(codex 4R MINOR 7 · n2 재시도): 지난 종결 트랜잭션이 못 지운 사용자 트리 사본을 이번 시작에 다시 지운다.
        pack_backup_sweep(&self.env.update_dir, &j.txn_id);
        let (digest, snap) = pack_user_snapshot(&self.env.update_dir, &j.txn_id, &self.env.cys_root).map_err(|e| fail(ErrCode::DiskLow, "PACK", e))?;
        // ★4판(Fable 3R M8) · ★5판(codex 4R M8-pro): 적용 전 팩 판 튜플(`.pack-version` + pro_revision) — 복구가 「커밋됐나」를 이것과 비교한다.
        let pre = pack_commit_tuple(&self.env.cys_root.join("pack"));
        if let Some(parent) = snap.parent() {
            super::journal::durable_write(&parent.join(PACK_PRE_VERSION), pre.as_bytes()).map_err(|e| fail(ErrCode::DiskLow, "PACK", e))?;
        }
        j.stage_tree_sha256 = digest;
        j.snapshot_dir = snap.to_string_lossy().to_string();
        Ok(())
    }

    fn pack_apply(&mut self, _j: &Journal) -> Step {
        let exe = self.env.old_cys.clone();
        let url = pack_manifest_url();
        let o = self.child(&exe, &["pack-update", "--manifest-url", &url])?;
        if o.status.success() {
            Ok(())
        } else if let Some(why) = pack_auto_hold_word(&String::from_utf8_lossy(&o.stderr)) {
            Err(fail(ErrCode::BuildInfoMismatch, "PACK_APPLY", why))
        } else {
            Err(fail(ErrCode::RotateFailed, "PACK_APPLY", format!("pack-update rc {:?}", o.status.code())))
        }
    }

    fn recover_pack(&mut self, j: &Journal) -> Result<bool, Fail> {
        let r = recover_pack_at(&self.env.update_dir, &self.env.cys_root, j);
        // ★5판(codex 4R MINOR 8): 복구 결과 기록의 to_version = 지금 팩 판(전진 완료 = 새 판 · 되돌림 = 옛 판)
        let now = std::fs::read_to_string(self.env.cys_root.join("pack").join(".pack-version")).map(|s| s.trim().to_string()).unwrap_or_default();
        if self.pack_to.is_none() && !now.is_empty() {
            self.pack_to = Some(now);
        }
        r
    }

    fn reconstructed_new(&self) -> bool {
        self.recon_new
    }

    fn reconstruct(&mut self, attempt: &Attempt) -> Result<bool, Fail> {
        // §3-11 저널 손상 재구성: 정식 자리 실물이 설치판(옛) 또는 후보(새) 중 정확히 하나와 같으면 확정.
        // ★2판(codex 1R C13): ① 맥 = 번들 바이너리를 실행(build-info)하기 **전에** codesign 엄격 + DR 핀 · 새 판으로 판정되면 cdhash 까지
        //   (verify_bundle 3겹) ② 윈 = 수용 본문은 서명 재검증된 것만(load_installer_manifest = verify_installer_dir).
        // ★4판(codex 3R N3′): 대조 원천 = **이번 시도**(호출자가 저널 txn 계보로 거른 `attempt`)의 S8 스냅샷뿐 · 옛 판이면 팩·사용자 트리 ·
        //   ★새 판이어도 사용자 트리(V5 와 같은 바이트 대조)는 대조·복원한다(팩 본문은 재기동의 init-pack 이 새 판으로 다시 깐다).
        let rj = |d: String| fail(ErrCode::JournalCorrupt, "reconstruct", d);
        let is_old = self.judge_canonical()?;
        self.recon_exe = Some(if is_old { self.env.old_cys.clone() } else { self.new_cys() });
        // ★후속 2판(agy 1R #1): 새 판 판정 = 정식 자리가 후보(candidate.json 복원본)의 판과 같다는 뜻 — 사본 저널의 판까지 같아야 그 사본으로
        //   S9 행을 다시 쓴다(후보·시도가 다른 실행의 것이면 재구성 불가).
        if !is_old && !super::mutant("U2-CANDSEQ") {
            let seq = attempt.journal.as_ref().map(|c| c.release_seq).unwrap_or(0);
            if seq != self.cand.release_seq {
                return Err(rj(format!("새 판 판정 · 시도 저널 사본 판 {seq} ≠ 후보 {}", self.cand.release_seq)));
            }
            // ★후속 3판(Opus 2R M1): (윈) 사본의 stage 해시 = 서명 재검증한 후보 행 sha256(S9b 재실행의 닻)
            let st = attempt.journal.as_ref().map(|c| c.stage_tree_sha256.as_str()).unwrap_or("");
            if self.env.os == Os::Win && st != self.cand.asset.sha256 {
                return Err(rj("새 판 판정 · 시도 저널 사본 stage 해시 ≠ 후보 행".into()));
            }
        }
        self.recon_new = !is_old;
        // ★5판(codex 4R N3″): 스냅샷 자리 없음 = S8 전(교체 0) — 옛 판이면 대조할 것 없음 · 새 판이면 모순(S9 는 S8 기록 뒤에만) = 사람 필요.
        let Some(snap) = attempt.snapshot_dir.as_deref().map(|d| PathBuf::from(d).join("cys")) else {
            return if is_old { Ok(false) } else { Err(rj("정식 자리 = 새 판인데 이번 시도 스냅샷 기록 없음".into())) };
        };
        let (old_cys, upd, root) = (self.env.old_cys.clone(), self.env.update_dir.clone(), self.env.cys_root.clone());
        // ★5판(Fable 4R M9): 새 판 갈래 = V5 와 같은 정의 — 기준선(B0)에서 사용자 미수정이었고 지금 새 설치 매니페스트와 일치하는 지침은
        //   벤더 갱신(RefreshUser)이라 옛 바이트로 되돌리지 않는다(되돌리면 새 매니페스트와 어긋나 재기동 init-pack 이 「사용자 수정」으로 오인).
        let refreshed: BTreeSet<String> = if is_old { BTreeSet::new() } else { refreshed_user_files(&root, attempt) };
        let protected_new = |rel: &str| reconstruct_protected_new(rel) || refreshed.contains(rel);
        let protected: &dyn Fn(&str) -> bool = if is_old { &reconstruct_protected } else { &protected_new };
        let mut stop = || self.rotate(&old_cys, true);
        reconstruct_trees(&upd, &root, &snap, protected, &mut stop).map_err(|f| rj(f.detail))
    }

    fn restart_after_reconstruct(&mut self) -> Step {
        let exe = self.recon_exe.clone().ok_or_else(|| fail(ErrCode::JournalCorrupt, "reconstruct", "판정 전 재기동"))?;
        self.rotate(&exe, false)?;
        // ★5판(codex 4R M5): rotate rc 0 만 믿지 않는다 — 본부 소켓이 응답할 때까지(상한 안) 실측.
        let until = std::time::Instant::now() + RESTART_ALIVE_WAIT;
        loop {
            if self.daemon_alive() {
                return Ok(());
            }
            if std::time::Instant::now() >= until {
                return Err(fail(ErrCode::JournalCorrupt, "reconstruct", "재기동 뒤 본부 데몬 응답 없음"));
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    fn daemon_alive(&mut self) -> bool {
        (self.env.rpc)("system.identify", json!({})).ok().and_then(|v| v.get("daemon_pid").and_then(|p| p.as_u64())).map(|p| p > 0).unwrap_or(false)
    }

    fn signal(&mut self, code: ErrCode) {
        super::notify::signal(&self.env.cys_root.join("pack"), code);
    }

    fn record(&mut self, j: Option<&Journal>, kind: Kind, f: Option<&Fail>) {
        let (kname, code) = match kind {
            Kind::Ok => ("ok", ErrCode::Ok),
            // ★1.1.23 F3: S2(자산 받기·풀기·검증) 보류 = 일시 원인도 백오프 칸을 남긴다(틱마다 222MB 다시 받기 방지 · notify `deferred_s2`).
            Kind::Deferred if f.is_some_and(|f| f.step == "S2") && !super::mutant("U23-S2COUNT") => ("deferred_s2", f.map(|f| f.code).unwrap_or(ErrCode::Ok)),
            Kind::Deferred => ("deferred", f.map(|f| f.code).unwrap_or(ErrCode::Ok)),
            Kind::Rollback => ("rollback", ErrCode::RollbackOk),
            Kind::RollbackFailed => ("rollback_failed", ErrCode::RollbackFailed),
            Kind::PackOk => ("pack_ok", ErrCode::Ok),
            Kind::JournalCorrupt => ("journal_corrupt", ErrCode::JournalCorrupt),
            Kind::SeatsBlocked => ("seats_blocked", ErrCode::JournalCorrupt),
        };
        let a = Some(self.cand.asset.clone());
        let o = super::notify::Outcome {
            kind: kname,
            code: if kind == Kind::Rollback { f.map(|f| f.code).unwrap_or(ErrCode::RollbackOk) } else { code },
            component: "cysr".into(),
            channel: self.env.channel.clone(),
            target: a.as_ref().map(|a| a.target.clone()).unwrap_or_default(),
            release_seq: j.map(|j| self.body_seq(j)).unwrap_or(0),
            from_release_seq: super::buildinfo::release_seq(),
            from_version: self.old_version.clone(),
            // ★4판(Fable 3R n1): 팩 결과(PACK_* 저널)는 새 팩 판(release_seq 0 = 본체 판 아님 · HANDOFF §0 계약)
            to_version: match j.map(|j| j.state) {
                Some(super::journal::State::PackApply | super::journal::State::PackRollback | super::journal::State::PackDone) => {
                    self.pack_to.clone().unwrap_or_default()
                }
                _ => self.cand.version.clone(),
            },
            force_permanent: f.map(|f| matches!(f.step.as_str(), "V5" | "V7") || (f.step == "S9b" && f.code == ErrCode::PackPlanHuman)).unwrap_or(false),
            detail: f.map(|f| super::errors::clip(&f.detail)).unwrap_or_default(),
            // ★넷째 고침(master#2cafae78 Q1·Q4): 실패 칸 detail = 「<단계>: <오류코드 낱말>」 뿐 — Fail.detail(자식 출력이 섞일 수 있는 자유 글)은 싣지 않는다.
            fail_detail: f.map(|f| super::notify::fail_detail(&f.step, if super::mutant("U23-CHILDTEXT") { f.detail.as_str() } else { f.code.word() })).unwrap_or_default(),
            notes_ko: self.cand.notes_ko.clone(),
        };
        let now = super::clock::wall_now();
        let rid = format!("{}:{}", j.map(|j| j.txn_id.as_str()).unwrap_or("-"), kname);
        let stamp = super::clock::now_stamp();
        let _ = super::notify::update_state(&self.env.update_dir, |m| super::notify::apply(m, &o, &rid, now, Some(&stamp)));
        if self.last_rotate_rc == Some(verify::ROTATE_RC_RESTORE_PARTIAL) {
            let (rel, rc) = (o.release_seq, verify::ROTATE_RC_RESTORE_PARTIAL);
            let _ = super::notify::update_state(&self.env.update_dir, |m| {
                m.insert("restore_partial".into(), json!({"release_seq": rel, "rc": rc, "at": now}));
            });
        }
        if !self.session_unverified.is_empty() {
            let (rel, roles) = (o.release_seq, self.session_unverified.clone());
            let _ = super::notify::update_state(&self.env.update_dir, |m| {
                m.insert("session_unverified".into(), json!({"release_seq": rel, "roles": roles, "at": now}));
            });
        }
        if kind != Kind::Deferred {
            if let Some(cd) = self.env.counsel_dir.clone() {
                let _ = super::notify::append_update(&cd, &o.from_version, &o.to_version, kname, now);
            }
            super::notify::signal(&self.env.cys_root.join("pack"), if kind == Kind::Ok { ErrCode::Ok } else { o.code });
        }
    }
}

impl RealOps {
    /// R3-4 임대 갱신(S6 끝). 세대 = S5 가 남긴 토큰(`q1`) — 없음 = 실패.
    /// ★깃발 꺼짐 = RPC 없이 통과(1.1.21 S6 끝 = 갱신 없음 · 옛 데몬은 `renew_gen` 을 몰라 「새 정비 모드」 로 읽는다 · 설계 §13-9). 뮤턴트 G31 = 깃발 무시.
    fn lease_renew(&mut self) -> Step {
        if !(self.n4_relax || super::mutant("G31")) {
            return Ok(());
        }
        let gen = self.q1.as_ref().map(|t| t.gen).ok_or_else(|| fail(ErrCode::RotateFailed, "S6", "S5 토큰 없음 — 임대 갱신 불가"))?;
        if super::mutant("G21") {
            return Ok(());
        }
        // ★codex s5-1R Q2: 응답이 `renewed: true` 일 때만 갱신 — S5 뒤 데몬이 1.1.21 판으로 바뀌면 `renew_gen` 을 모르는 그 데몬은
        //   「새 정비 세션」 토큰으로 답한다(성공처럼 보임 · v1.1.21 update_hold.rs:115) → 갱신 아님 = S6 실패(보류). 뮤턴트 G34 = 아무 성공이나 갱신.
        let v = (self.env.rpc)("update.quiesce", json!({"txn": self.token, "renew_gen": gen, "ttl_secs": super::quiesce::DEFAULT_TTL_SECS}))
            .map_err(|e| fail(ErrCode::RotateFailed, "S6", format!("정비 모드 임대 갱신 실패 — {e}")))?;
        if v["renewed"] == Value::Bool(true) || super::mutant("G34") {
            Ok(())
        } else {
            Err(fail(ErrCode::RotateFailed, "S6", "정비 모드 임대 갱신 실패 — 데몬이 갱신을 모름(옛 판 데몬 · 새 정비 세션으로 답함)"))
        }
    }

    /// S2 A2 서명 받기(4 KiB 상한 · 자산 1홉 규칙) — 시험은 `asset_get` 주입(⑫ 롤백 자산 받기와 같은 이음매 · cysr-118-a2-sigformat).
    fn fetch_a2_sig(&self, url: &str) -> Result<Vec<u8>, String> {
        #[cfg(test)]
        if let Some(g) = &self.asset_get {
            return g(url, 4096);
        }
        super::net::fetch(url, super::url::Hop::AssetFirst, 4096).map(|f| f.bytes).map_err(|e| format!("{e:?}"))
    }

    /// ★후속 3판(Opus 2R M1): stage 설치기 = 원점 stage 의 `setup.exe` · 크기·sha256 = 후보 행 · 저널 `stage_tree_sha256` = 후보 행 · A2 서명
    /// (`setup.exe.sig` · S2 가 둔 것) 검증 — 하나라도 어긋남 = 실행 0.
    fn verify_stage_installer(&self, j: &Journal) -> Step {
        let f = |d: String| fail(ErrCode::WinA2SigBad, "S9b", d);
        if super::mutant("U2-STAGESIG") {
            return Ok(());
        }
        let a = self.asset()?;
        let stage = self.stage_dir(j).ok_or_else(|| f("저널 원점 txn 없음".into()))?;
        let exe = stage.join(SETUP);
        if Path::new(&j.stage_path) != exe {
            return Err(f(format!("stage_path ≠ 원점 stage 의 {SETUP}")));
        }
        let bytes = std::fs::read(&exe).map_err(|e| f(e.to_string()))?;
        if bytes.len() as u64 != a.size || super::feed::sha256_hex(&bytes) != a.sha256 || j.stage_tree_sha256 != a.sha256 {
            return Err(f("stage 설치기 크기·sha256 ≠ 후보 행".into()));
        }
        let sig = std::fs::read(stage.join(SETUP_SIG)).map_err(|e| f(format!("{SETUP_SIG}: {e}")))?;
        let kr = super::keys::UpdateKeyring::embedded().map_err(f)?;
        kr.verify_any(super::keys::Purpose::WinAsset, &bytes, &sig, super::clock::wall_now()).map_err(|e| f(format!("A2 서명: {e}")))
    }

    /// ★후속 2판 ⑫: 설치판(`seq`) 롤백 자산을 채운다(윈만 · 맥 = 정식 자리 옛 번들이 롤백 자산) — 실패 = `update.no_rollback_asset`(일시 =
    /// 6h·12h·24h·48h 백오프 · §3-10 MA7) + 사유 1줄(조용한 보류 0).
    fn fill_rollback_assets(&self, seq: u64, step: &str) -> Step {
        if super::mutant("U2-FILL") {
            return Err(fail(ErrCode::NoRollbackAsset, step, "설치판 롤백 자산 없음"));
        }
        #[cfg(test)]
        if let Some(g) = &self.asset_get {
            let kr = super::keys::UpdateKeyring::embedded().map_err(|e| fail(ErrCode::NoRollbackAsset, step, e))?;
            let base = super::net::feed_base(cfg!(debug_assertions), |k| std::env::var(k).ok());
            let get_feed = |rel: &str| super::net::fetch_feed_file(&base, rel).map(|f| f.bytes).map_err(|e| format!("{e:?}"));
            return fill_installer_dir(&self.env.update_dir, seq, &kr, &get_feed, g.as_ref())
                .map(|_| ())
                .map_err(|e| fail(ErrCode::NoRollbackAsset, step, format!("설치판 롤백 자산 받기(보관소): {e}")));
        }
        fill_rollback_assets_net(&self.env.update_dir, seq).map(|_| ()).map_err(|e| fail(ErrCode::NoRollbackAsset, step, e))
    }

    /// 재구성의 정식 자리 판정(★2판 C13 그대로) — true = 설치판(옛) · false = 후보(새) · 어느 쪽도 아님 = Err(사람 필요).
    fn judge_canonical(&self) -> Result<bool, Fail> {
        let rj = |d: String| fail(ErrCode::JournalCorrupt, "reconstruct", d);
        #[cfg(test)]
        if let Some(v) = self.judge_is_old {
            return Ok(v);
        }
        let old = self.expect_old();
        let new = self.expect_new().ok();
        Ok(match self.env.os {
            Os::Mac => {
                let canon = super::mac::real_path(&self.env.canonical_app, "reconstruct").map_err(|f| rj(f.detail))?;
                super::mac::verify_signature_pin(&canon).map_err(|f| rj(format!("서명 검증 전 실행 거부: {}", f.detail)))?;
                let found = super::mac::bundle_ident(&canon);
                match (&found, &new) {
                    (Some(f), _) if f == &old => true,
                    (Some(f), Some(n)) if f == n => {
                        super::mac::verify_bundle(&canon, self.cand.asset.cdhash.as_deref().unwrap_or(""), n).map_err(|f| rj(f.detail))?;
                        false
                    }
                    _ => return Err(rj("정식 자리 번들 = 어느 판과도 불일치".into())),
                }
            }
            Os::Win => {
                let older = load_installer_manifest(&self.installers_dir(old.release_seq));
                let newer = self.asset().ok().and_then(|a| a.payload_manifest.clone()).filter(|m| !m.is_empty());
                match (older, newer) {
                    (Some(m), _) if super::payload::verify_install(&self.env.install_dir, &m, None).ok() => true,
                    (_, Some(m)) if super::payload::verify_install(&self.env.install_dir, &m, None).ok() => false,
                    _ => return Err(rj("설치 폴더 = 서명 검증된 수용 매니페스트와 불일치".into())),
                }
            }
        })
    }

    fn old_payload_ok(&self, j: &Journal) -> bool {
        load_installer_manifest(&self.installers_dir(j.from_release_seq))
            .map(|m| super::payload::verify_install(&self.env.install_dir, &m, None).ok())
            .unwrap_or(false)
    }
}

/// ★1.1.22(cysr-1122-gates · 안 A): S5 의 「지금 도는 일정 명령 0」 판정(순수) — 데몬 `schedule.status` 의 `running_commands`.
/// 0 = 통과 · >0 = 실패 · RPC 실패·칸 없음(옛 데몬)·null(기록 판독 불가) = 실패(모름 = 안 바꿈). 뮤턴트 G9 = 「모름 = 통과」.
/// ★A(master#d9291f78): 데몬 묶음 안 다른 프로세스도 같은 판정(`sched::schedule_busy` · 내장 갱신 잡 셸 가지만 제외). 실패 = 보류(실패 횟수 안 셈 · notify.rs:117).
pub(crate) fn s5_schedule_idle(v: Result<Value, String>) -> Result<(), String> {
    match v.ok().and_then(|v| super::sched::schedule_busy(&v)) {
        Some((0, _)) => Ok(()),
        Some((n, note)) => Err(format!("일정 명령 실행 중 {n}개{note}")),
        None if super::mutant("G9") => Ok(()),
        None => Err("일정 명령 실행 수 모름".into()),
    }
}

/// S6·S8b 재확인: 봉투·폐기문을 다시 받아 같은 `release_seq` · halt 아님 · 후보 폐기 아님 · 설치판 폐기 무변화.
// ── ★2판(codex 1R C14): 팩 참가자 ↔ 전역 상태기 ─────────────────────────────────────────────

fn user_snapshot_filter(root: &Path) -> impl Fn(&str) -> bool + '_ {
    move |rel: &str| {
        let first = rel.split('/').next().unwrap_or_default();
        (first == "local" || first.starts_with("pack")) && (root.join(rel).is_dir() || verify::is_user_path(rel))
    }
}

/// (★2판 C14 · ⚠CLI 미배선 — 윈 CI T8 뒤 철회: 앱 기동 init-pack 마다 PACK_APPLY 가 데몬 부팅을 막고 설치기와 겹친다 · HANDOFF §5 ⓗ 📌)
/// 팩을 바꾸는 트랜잭션 소유자가 바꾸기 전에 부른다: 비종결 저널이 있으면 거부(복구 먼저) ·
/// 사용자 트리 사본(`backup/pack-<txn>/user`)과 요약 해시를 저널 PACK_APPLY 에 고정(`stage_tree_sha256` = 해시 · `snapshot_dir` = 사본).
pub fn pack_txn_begin(update_dir: &Path, txn_id: &str, epoch: u64, cys_root: &Path) -> Result<(), String> {
    use super::journal::{self, ReadOutcome, State};
    match journal::read(update_dir) {
        ReadOutcome::Ok(j) if !j.state.is_terminal() => return Err(format!("복구 대기 저널 {}", j.state.name())),
        ReadOutcome::Corrupt(e) | ReadOutcome::Degraded(_, e) => return Err(format!("저널 손상 {e}")),
        _ => {}
    }
    let (digest, snap) = pack_user_snapshot(update_dir, txn_id, cys_root)?;
    journal::advance(update_dir, txn_id, epoch, State::Locked, |_| {}).map_err(|e| format!("{e:?}"))?;
    journal::advance(update_dir, txn_id, epoch, State::PackApply, |n| {
        n.stage_tree_sha256 = digest.clone();
        n.snapshot_dir = snap.to_string_lossy().to_string();
    })
    .map_err(|e| format!("{e:?}"))?;
    Ok(())
}

/// 사용자 트리 요약 해시 + 사본(`backup/pack-<txn>/user`) — PACK_APPLY 의 고정값.
pub fn pack_user_snapshot(update_dir: &Path, txn_id: &str, cys_root: &Path) -> Result<(String, PathBuf), String> {
    let digest = verify::user_tree_digest(cys_root)?;
    // ★후속 3판(Opus 2R m8): 경로 성분 = 검증된 토큰만
    if !super::journal::valid_txn(txn_id) {
        return Err(format!("팩 사본 자리 토큰 형식 밖: {txn_id:?}"));
    }
    let snap = super::snapshot::backup_root(update_dir).join(format!("pack-{txn_id}")).join("user");
    let _ = super::snapshot::remove_dir_within(&snap.parent().unwrap_or(&snap).to_path_buf(), &snap);
    super::snapshot::take(cys_root, &snap, &user_snapshot_filter(cys_root))?;
    Ok((digest, snap))
}

/// 팩 매니페스트(설계 §3-8 · 앱 `main.rs` 상수와 같은 자리) — 디버그·시험 빌드만 `CYS_UPDATE_PACK_MANIFEST_URL` 덮어쓰기.
pub fn pack_manifest_url() -> String {
    let default = "https://github.com/oogisoogi/cys-ro/releases/latest/download/pack-manifest.json".to_string();
    if cfg!(debug_assertions) {
        std::env::var("CYS_UPDATE_PACK_MANIFEST_URL").ok().filter(|v| !v.is_empty()).unwrap_or(default)
    } else {
        default
    }
}

/// `pack-update` stderr 의 원격 계획 자동 보류 줄(`pack-auto-hold: …`) — 사유.
pub fn pack_auto_hold(stderr: &str) -> Option<String> {
    stderr.lines().find_map(|l| l.split_once("pack-auto-hold:").map(|(_, w)| format!("팩 자동 보류:{}", w.trim_end())))
}

/// ★넷째 고침(master#2cafae78 Q5): `pack-auto-hold:` 표식이 있으면 사유 = 「팩 자동 보류: <고정 낱말>」 — 콜론 뒤 자식 글은 싣지 않는다.
/// 낱말 = cys `pack_plan_auto_allowed` 의 거부 갈래 열거(차단 = blocked · 강제 치유 = heal · 3-way 병합 = merge3 · .new 병치 = merge_new) · 모름 = other.
/// 판정(표식이 있으면 보류)은 [`pack_auto_hold`] 와 같다.
pub fn pack_auto_hold_word(stderr: &str) -> Option<String> {
    let why = pack_auto_hold(stderr)?;
    let w = if why.contains("차단") {
        "blocked"
    } else if why.contains("강제 치유") {
        "heal"
    } else if why.contains("3-way") {
        "merge3"
    } else if why.contains(".new 병치") {
        "merge_new"
    } else {
        "other"
    };
    Some(format!("팩 자동 보류: {w}"))
}

/// `pack-update --dry-run` 출력 판독(순수): Some(true) = 반영 가능 · Some(false) = 이미 최신·본체 대기(binary-too-old = 정상) · None = 실패.
pub fn parse_pack_dry_run(rc_ok: bool, stdout: &str, stderr: &str) -> Option<bool> {
    if stderr.contains("binary-too-old") {
        return Some(false);
    }
    if !rc_ok {
        return None;
    }
    if stdout.contains("dry-run: 검증·게이트 통과") {
        Some(true)
    } else if stdout.contains("이미 최신") {
        Some(false)
    } else {
        None
    }
}

/// 재구성 뒤 재기동 생존 확인 상한.
/// V3 세션 등록 기다림 상한 · 간격(`settled_seats`).
const SESSION_WAIT: std::time::Duration = std::time::Duration::from_secs(if cfg!(test) { 1 } else { 60 });
const SESSION_POLL: std::time::Duration = std::time::Duration::from_millis(if cfg!(test) { 20 } else { 500 });
const RESTART_ALIVE_WAIT: std::time::Duration = std::time::Duration::from_secs(if cfg!(test) { 2 } else { 20 });

/// ★5판(codex 4R MINOR 6): 팩 적용 공간식 = 전개 크기 × 2(파일 반영 + 팩 저널 백업) + 사용자 트리 사본 + 예약(N7 과 같은 2 GiB) ·
/// 여유 판독 불가 = 보류.
pub fn pack_space_verdict(free: Option<u64>, unpacked: u64, user: u64) -> Result<(), String> {
    let need = unpacked.saturating_mul(2).saturating_add(user).saturating_add(super::snapshot::RESERVE_BYTES);
    match free {
        Some(f) if f >= need => Ok(()),
        Some(f) => Err(format!("팩 적용 공간 부족(여유 {f} < 필요 {need} = 전개 {unpacked}×2 + 사용자 사본 {user} + 예약)")),
        None => Err("여유 공간 판독 불가".into()),
    }
}

/// ★5판(n2 재시도): `backup/pack-*` 중 지금 txn 이 아닌 것(종결 뒤 정리 실패분) 삭제 — 실패는 다음 팩 갱신이 다시 시도.
pub fn pack_backup_sweep(update_dir: &Path, keep_txn: &str) {
    let root = super::snapshot::backup_root(update_dir);
    let Ok(rd) = std::fs::read_dir(&root) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with("pack-") && n != format!("pack-{keep_txn}") {
            if let Err(err) = super::snapshot::remove_dir_within(&root, &e.path()) {
                eprintln!("[update] 팩 사본 정리 실패(다음 갱신이 재시도): {n}: {err}");
            }
        }
    }
}

/// 팩 적용 전 판 기록 파일(`backup/pack-<txn>/pre-version`).
pub const PACK_PRE_VERSION: &str = "pre-version";

/// ★4판(Fable 3R M8): PACK_APPLY·PACK_ROLLBACK 복구 — ① 팩 저널 자가치유(`pack::recover_pack_journal` · 커밋됨 = 정리 · 미커밋 =
/// 되돌림) ② 커밋 판정 = 지금 `.pack-version` ≠ 적용 전 판(`pre-version`) → **전진 완료**(사용자 트리 무접촉 — 새 팩이 RefreshUser 로
/// 고친 지침을 옛 사본으로 되돌리면 영구 혼합 팩) ③ 아니면(되돌려짐·미적용) 사용자 트리 해시 대조·복원. 적용 전 판 기록이 없으면 ③(보수).
/// ★5판(codex 4R M8-pro): 팩 저널 자가치유가 이제 저널의 **명시 커밋 기록**으로 전진/되돌림을 가르므로(같은 base 판 pro_revision 전진
/// 포함), 그 뒤 판정은 (`.pack-version`, pro_revision) 튜플이 적용 전과 다른가다. Ok(true) = 전진 완료(사용자 트리 무접촉) · Ok(false) =
/// 되돌림·미적용 → 사용자 트리 대조·복원 완료.
pub fn recover_pack_at(update_dir: &Path, cys_root: &Path, j: &Journal) -> Result<bool, Fail> {
    crate::pack::recover_pack_journal().map(|_| ()).map_err(|e| fail(ErrCode::RollbackFailed, "PACK", e))?;
    let snap = Path::new(&j.snapshot_dir);
    let pre = snap.parent().and_then(|p| std::fs::read_to_string(p.join(PACK_PRE_VERSION)).ok()).map(|s| s.trim().to_string());
    let now = pack_commit_tuple(&cys_root.join("pack"));
    if pack_committed(pre.as_deref(), &now) && !super::mutant("U2-PACKCOMMIT") {
        return Ok(true);
    }
    // ★2판(codex 1R C14): 되돌려진 팩 = 사용자 트리 해시 대조·복원까지 성공해야 PACK_DONE.
    let q = super::snapshot::quarantine_dir(update_dir, &j.txn_id);
    pack_user_tree_restore(cys_root, &j.stage_tree_sha256, snap, &q).map_err(|e| fail(ErrCode::RollbackFailed, "PACK", e))?;
    Ok(false)
}

/// 팩 커밋 튜플 `<.pack-version>#<pro_revision>`(`.pack-state.json` 없음 = 0 · 손상 = `?`) · 판 없음 = 빈 문자열.
pub fn pack_commit_tuple(pack_dir: &Path) -> String {
    let v = std::fs::read_to_string(pack_dir.join(".pack-version")).map(|s| s.trim().to_string()).unwrap_or_default();
    if v.is_empty() {
        return String::new();
    }
    let rev = match crate::pack::read_pack_state(pack_dir) {
        crate::pack::PackStateRead::Valid(st) => st.pro_revision.to_string(),
        crate::pack::PackStateRead::Absent => "0".into(),
        crate::pack::PackStateRead::Corrupt(_) => "?".into(),
    };
    format!("{v}#{rev}")
}

/// 커밋 판정(순수): 적용 전 튜플 기록이 있고 지금 튜플이 판독 가능(비어 있지 않음 · 손상 `?` 아님)하며 다르면 커밋됨. 판독 불가 =
/// 미커밋 쪽(사용자 트리 대조 — 저널 자가치유가 이미 팩 본문을 정리했다).
pub fn pack_committed(pre: Option<&str>, now: &str) -> bool {
    matches!(pre, Some(p) if !now.is_empty() && !now.ends_with("#?") && p != now)
}

/// dry-run 출력의 새 팩 판(「팩 <판> 반영 가능」) — 결과 기록용(n1).
pub fn parse_pack_version(stdout: &str) -> Option<String> {
    let i = stdout.find("(팩 ")? + "(팩 ".len();
    let rest = &stdout[i..];
    let v: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
    (!v.is_empty()).then_some(v)
}

/// 성공 종결 — PACK_DONE + 사용자 트리 사본 정리.
pub fn pack_txn_end(update_dir: &Path, txn_id: &str, epoch: u64) -> Result<(), String> {
    super::journal::advance(update_dir, txn_id, epoch, super::journal::State::PackDone, |_| {}).map_err(|e| format!("{e:?}"))?;
    let br = super::snapshot::backup_root(update_dir);
    if super::journal::valid_txn(txn_id) {
        let _ = super::snapshot::remove_dir_within(&br, &br.join(format!("pack-{txn_id}")));
    }
    Ok(())
}

/// PACK 복구 뒤 사용자 트리 검증·복원(순수에 가까움 · 시험 대상): 지금 해시 = 고정값이면 끝 · 아니면 사본으로 사용자 경로만 복원(나머지
/// 보호) → 다시 같아야 Ok.
pub fn pack_user_tree_restore(cys_root: &Path, want_digest: &str, snap: &Path, quarantine: &Path) -> Result<(), String> {
    if want_digest.is_empty() {
        return Err("저널에 사용자 트리 해시 없음".into());
    }
    if verify::user_tree_digest(cys_root)? == want_digest {
        return Ok(());
    }
    super::snapshot::restore(cys_root, snap, quarantine, &|rel: &str| !verify::is_user_path(rel), None)?;
    if verify::user_tree_digest(cys_root)? != want_digest {
        return Err("복원 뒤 사용자 트리 해시 불일치".into());
    }
    Ok(())
}

/// 재구성 복원 보호 경로(`~/.cys` 기준): 팩·사용자 트리 밖(`cys_filter` 거짓) · 갱신 폴더 · 앱 알림 장부(`app-notify.json`·`.lock` —
/// 어떤 경우에도 복원 금지 · U4 접점).
pub fn reconstruct_protected(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or_default();
    !RealOps::cys_filter(rel) || rel.split('/').next() == Some("update") || name == "app-notify.json" || name == "app-notify.lock"
}

/// ★4판(codex 3R N3′): 정식 자리 = 새 판일 때의 재구성 보호 — 사용자 트리([`verify::is_user_path`] · V5 와 같은 정의)만 대조·복원하고
/// 팩 본문은 무접촉(새 판 팩은 재기동 init-pack 몫).
pub fn reconstruct_protected_new(rel: &str) -> bool {
    reconstruct_protected(rel) || !verify::is_user_path(rel)
}

/// ★5판(Fable 4R M9): 이번 시도 기준선(B0)에서 미수정(`pristine`)이었고 지금도 설치 매니페스트와 일치하는 사용자 파일(`~/.cys` 기준 상대 경로).
/// 기준선이 없으면 빈 집합(전부 대조·복원 = 사용자 바이트 보존 쪽).
pub fn refreshed_user_files(cys_root: &Path, attempt: &Attempt) -> BTreeSet<String> {
    let b0: BTreeSet<String> = attempt
        .baseline
        .as_ref()
        .and_then(|v| serde_json::from_value::<Baseline>(v.clone()).ok())
        .map(|b| b.user.pristine)
        .unwrap_or_default();
    if b0.is_empty() {
        return b0;
    }
    let now = verify::collect_user_tree(cys_root).map(|t| t.pristine).unwrap_or_default();
    b0.intersection(&now).cloned().collect()
}

/// 손상 저널 재구성의 트리 단계(★3판 N3 · ★4판 N3′): 원천 = 호출자가 넘긴 **이번 시도** 스냅샷(`snap` = `<S8 자리>/cys`)뿐 · 대조
/// (`snapshot::diff_in` · 범위 = 팩·사용자 트리 · n3) → 전부 같음 = 손대지 않음(Ok(false)) · 어긋남 = `stop()`(데몬 정지 · 실패 = 복원 0)
/// 뒤 `protected` 밖만 복원(격리 키 = `reconstruct-<벽시계 ns>-<pid>` · m4) → Ok(true). 상태 폴더는 대상이 아니다.
pub fn reconstruct_trees(update_dir: &Path, cys_root: &Path, snap: &Path, protected: &dyn Fn(&str) -> bool, stop: &mut dyn FnMut() -> Step) -> Result<bool, Fail> {
    let f = |d: String| fail(ErrCode::JournalCorrupt, "reconstruct", d);
    if !snap.join(super::snapshot::MANIFEST_FILE).exists() {
        return Ok(false);
    }
    let plan = super::snapshot::diff_in(cys_root, snap, &RealOps::cys_filter, protected).map_err(f)?;
    if plan.iter().all(|a| matches!(a, super::snapshot::Action::Keep(_) | super::snapshot::Action::Protected(_))) {
        return Ok(false);
    }
    stop().map_err(|e| f(format!("복원 전 데몬 정지 실패: {}", e.detail)))?;
    let q = super::snapshot::quarantine_dir(update_dir, &format!("reconstruct-{}", super::clock::unique_key()));
    super::snapshot::restore_in(cys_root, snap, &q.join("cys"), &RealOps::cys_filter, protected, None).map_err(f)?;
    Ok(true)
}

/// ★2판 C13: 판 `seq` 의 스냅샷(`backup/<seq>-<txn>`) 중 두 뿌리가 모두 검증되는 가장 최근 것(수정 시각) — 저널 손상 재구성용.
pub fn latest_verified_snapshot(update_dir: &Path, seq: u64) -> Option<PathBuf> {
    let root = super::snapshot::backup_root(update_dir);
    let mut c: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().split_once('-').map(|(s, _)| s == seq.to_string()).unwrap_or(false))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    c.sort();
    c.into_iter().rev().map(|(_, p)| p).find(|p| ["state", "cys"].iter().all(|n| super::snapshot::verify(&p.join(n)).is_ok()))
}

/// ★codex skt6a-r1 #3(rotate·업데이터 사전 점검 공용 · 순수): `org.status` 응답 → 입양 상태. 「칸 없음」(입양 노브 끔 · 옛 판) = Ok(None) ·
/// 칸 = 객체 = Ok(Some) · 응답 못 받음 · 응답이 객체 아님 · `daemon` 객체 없음(초판부터 있는 칸) · 칸이 객체 아님 = Err(막힘 사유).
/// 실패를 「노브 끔」으로 읽으면(fail-open) 산 seatkeep 을 쥔 데몬을 입양 못 하는 판으로 바꿀 수 있다.
pub fn seat_adopt_status(org: Result<Value, String>) -> Result<Option<Value>, String> {
    let v = org.map_err(|e| format!("입양 점검: org.status 응답 없음({e})"))?;
    let Some(d) = v.get("daemon").filter(|d| d.is_object()) else {
        return Err("입양 점검: org.status 모양 다름(daemon 칸 없음)".into());
    };
    match d.get("seat_adopt") {
        None | Some(Value::Null) => Ok(None),
        Some(sa) if sa.is_object() => Ok(Some(sa.clone())),
        Some(_) => Err("입양 점검: org.status 모양 다름(seat_adopt 가 객체 아님)".into()),
    }
}

/// 저널 `snapshot_manifest_sha256`(= `state:<sha>,cys:<sha>`)에서 뿌리 하나의 값.
pub fn journal_snapshot_sha(j: &Journal, name: &str) -> Option<String> {
    j.snapshot_manifest_sha256.split(',').find_map(|kv| kv.split_once(':').filter(|(k, _)| *k == name).map(|(_, v)| v.to_string()))
}

pub fn reconfirm(dir: &Path, channel: &str, first: &Candidate) -> Step {
    let now = super::clock::wall_now();
    let id = super::buildinfo::read_install_id(dir);
    let (res, _) = super::check::fetch_and_verify(dir, channel, now, id.as_deref().map(super::feed::rollout_bucket));
    let o = res.map_err(|e| fail(ErrCode::RotateFailed, "S6", e))?;
    same_decision(first, &o)
}

/// 재확인 판정(순수).
pub fn same_decision(first: &Candidate, again: &super::feed::FeedOutcome) -> Step {
    if again.halt {
        return Err(fail(ErrCode::RotateFailed, "S6", "halt"));
    }
    if again.verdict != super::feed::Verdict::Apply {
        return Err(fail(again.code, "S6", format!("판정 {}", again.verdict.as_str())));
    }
    if again.release_seq != Some(first.release_seq) || again.installed_revoked != first.installed_revoked {
        return Err(fail(ErrCode::RotateFailed, "S6", "release_seq·폐기 바뀜"));
    }
    Ok(())
}

/// 설치판 본문(`installers\<seq>\release.json` 의 이 기판 행 `payload_manifest`).
/// 보존 판 본문의 페이로드 매니페스트 — ★2판 C10: 서명 재검증을 통과한 본문만(폴더 이름 = seq).
pub fn load_installer_manifest(dir: &Path) -> Option<Vec<super::feed::PayloadEntry>> {
    let seq: u64 = dir.file_name()?.to_str()?.parse().ok()?;
    verify_installer_dir(dir, seq, false).ok().map(|v| v.manifest).filter(|m| !m.is_empty())
}

/// zip 항목 이름(`unzip -Z1`).
fn zip_names(zip: &Path) -> Result<Vec<String>, String> {
    let o = crate::hidden_command("/usr/bin/unzip").arg("-Z1").arg(zip).output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err("unzip -Z1 실패".into());
    }
    Ok(String::from_utf8_lossy(&o.stdout).lines().map(str::to_string).collect())
}

/// 폴더 트리 해시(상대 경로·파일 sha256 정렬 목록의 sha256 · 심링크 = 대상 문자열).
pub fn tree_sha(root: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    let mut rows = Vec::new();
    while let Some((d, pre)) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let rel = format!("{pre}/{}", e.file_name().to_string_lossy());
            let md = std::fs::symlink_metadata(e.path()).map_err(|e| e.to_string())?;
            if md.file_type().is_symlink() {
                rows.push(format!("L {rel} {}", std::fs::read_link(e.path()).map_err(|e| e.to_string())?.display()));
            } else if md.is_dir() {
                stack.push((e.path(), rel));
            } else {
                rows.push(format!("F {rel} {}", super::snapshot::sha256_file(&e.path())?.0));
            }
        }
    }
    rows.sort();
    for r in rows {
        h.update(r.as_bytes());
        h.update(b"\n");
    }
    Ok(format!("{:x}", h.finalize()))
}

/// T6b S6 입양 점검 판정(순수): JSON 아님(새 판이 점검 모름) = 막힘 · 막힘 중 **지금 데몬의 미결**(`current_pending`)은 빼고 보고만
/// (독립 검증 skt6 주요 1 — 세면 업데이트가 영영 막힘) · 나머지가 있으면 막힘 · Ok = 뺀 skid.
pub(crate) fn seat_adopt_precheck_verdict(rc: Option<i32>, stdout: &[u8], current_pending: &[String]) -> Result<Vec<String>, String> {
    let v: serde_json::Value =
        serde_json::from_slice(stdout).map_err(|_| format!("seat_adopt_precheck_unreadable: 새 판 cysd 가 입양 점검을 모름(rc {rc:?})"))?;
    let blocked = v["blocked"].as_array().cloned().unwrap_or_default();
    if blocked.is_empty() && rc != Some(0) {
        return Err(format!("seat_adopt_precheck_unreadable: rc {rc:?} 와 내용(막힘 0)이 어긋남"));
    }
    let (already, new): (Vec<&serde_json::Value>, Vec<&serde_json::Value>) =
        blocked.iter().partition(|b| b["skid"].as_str().is_some_and(|k| current_pending.iter().any(|p| p == k)));
    if new.is_empty() {
        return Ok(already.iter().filter_map(|b| b["skid"].as_str().map(str::to_string)).collect());
    }
    let list: Vec<String> = new.iter().map(|b| format!("{}:{}", b["skid"].as_str().unwrap_or("?"), b["reason"].as_str().unwrap_or("?"))).collect();
    Err(format!("seat_adopt_precheck_blocked: 새 판이 입양 못 하는 seatkeep {}개 [{}] (rc {rc:?})", new.len(), list.join(", ")))
}

#[cfg(test)]
#[path = "realops_1123_tests.rs"]
mod tests_1123;

#[cfg(test)]
#[path = "verify_1123_tests.rs"]
mod verify_1123;

#[cfg(test)]
mod tests {
    /// ★codex skt6a-r1 #3: `org.status` 응답 → 입양 상태 판정표. 칸 없음(노브 끔·옛 판) = None · 응답 실패·모양 다름 = 막힘.
    #[test]
    fn seat_adopt_status_fails_closed_on_error_or_shape() {
        assert_eq!(seat_adopt_status(Ok(json!({"daemon": {"version": "1.1.15"}}))), Ok(None), "칸 없음 = 노브 끔");
        assert_eq!(seat_adopt_status(Ok(json!({"daemon": {"seat_adopt": null}}))), Ok(None));
        let sa = json!({"pending": [], "adoptable_surfaces": []});
        assert_eq!(seat_adopt_status(Ok(json!({"daemon": {"seat_adopt": sa.clone()}}))), Ok(Some(sa)));
        for (case, org) in [
            ("응답 없음", Err("connection refused".to_string())),
            ("객체 아님", Ok(json!("x"))),
            ("daemon 없음", Ok(json!({"surfaces": []}))),
            ("daemon 객체 아님", Ok(json!({"daemon": 1}))),
            ("seat_adopt 객체 아님", Ok(json!({"daemon": {"seat_adopt": true}}))),
        ] {
            assert!(seat_adopt_status(org).is_err(), "{case} = 막힘이어야 한다");
        }
    }

    /// ★codex skt6a-r1 #3: 업데이터 S6 점검 — org.status 실패 = S6 Err(보류) · 점검 cysd 실행 0. 칸 없음 = 점검 없음(Ok).
    #[cfg(unix)]
    #[test]
    fn s6_precheck_blocks_when_org_status_fails() {
        let (d, _upd, _root, mut ops) = recon_rig("s6org");
        let j = super::super::journal::Journal::new("fedcba9876543210fedcba9876543210", 2);
        ops.env.rpc = Box::new(|_, _| Err("데몬 응답 없음".into()));
        let e = ops.seat_adopt_precheck(&j).expect_err("응답 실패 = 막힘");
        assert_eq!((e.code, e.step.as_str()), (ErrCode::RotateFailed, "S6"), "{e:?}");
        ops.env.rpc = Box::new(|_, _| Ok(json!({"daemon": {"seat_adopt": "?"}})));
        assert!(ops.seat_adopt_precheck(&j).is_err(), "모양 다름 = 막힘");
        ops.env.rpc = Box::new(|_, _| Ok(json!({"daemon": {"version": "x"}})));
        assert!(ops.seat_adopt_precheck(&j).is_ok(), "칸 없음 = 점검 없음");
        assert!(calls(&d).is_empty(), "점검 cysd 실행 0: {:?}", calls(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 되감기 시험 틀: recon_rig + 스냅숏 2뿌리(저널에 sha 고정) · 정식 자리 = 새 판 · 새 판 cysd(`--end-keepers` = `ek.rc`·`ek.out`) ·
    /// 옛 번들 cysd(`--adopt-check` = `old.aware` 있으면 JSON · 없으면 rc 2) · 호출은 모두 calls.log.
    #[cfg(unix)]
    fn rb_rig(tag: &str) -> (PathBuf, RealOps, super::super::journal::Journal) {
        use std::os::unix::fs::PermissionsExt;
        let (d, _upd, root, mut ops) = recon_rig(tag);
        std::fs::create_dir_all(d.join("state")).unwrap();
        std::fs::write(d.join("state/s.json"), "{}").unwrap();
        let snap = d.join("snap");
        let a = super::super::snapshot::take(&d.join("state"), &snap.join("state"), &|_| true).unwrap();
        let b = super::super::snapshot::take(&root, &snap.join("cys"), &RealOps::cys_filter).unwrap();
        let mut j = super::super::journal::Journal::new("fedcba9876543210fedcba9876543210", 2);
        j.snapshot_dir = snap.to_string_lossy().into_owned();
        j.snapshot_manifest_sha256 = format!("state:{a},cys:{b}");
        let log = d.join("calls.log");
        let new_cysd = format!(
            "#!/bin/sh\necho \"cysd $*\" >> '{l}'\ncase \"$*\" in\n  *--end-keepers*) cat '{d}/ek.out' 2>/dev/null; exit $(cat '{d}/ek.rc' 2>/dev/null || echo 0);;\nesac\nexit 0\n",
            l = log.display(),
            d = d.display()
        );
        let old_cysd = format!(
            "#!/bin/sh\necho \"oldcysd $*\" >> '{l}'\n[ -e '{d}/old.aware' ] && {{ echo '{{}}'; exit 0; }}\necho 'error: unexpected argument' >&2\nexit 2\n",
            l = log.display(),
            d = d.display()
        );
        for (p, body) in [(d.join("app/Contents/MacOS/cysd"), new_cysd), (d.join("oldb/Contents/MacOS/cysd"), old_cysd)] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, body).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::write(d.join("ek.out"), r#"{"ended":1,"failed":[],"foreign":0}"#).unwrap();
        ops.canon_override = Some(Canon::New);
        ops.old_bundle_override = Some(d.join("oldb"));
        (d, ops, j)
    }

    /// ★codex skt6a-r1 #1(blocking) 실패 주입: 스냅숏 검증 실패 = 데몬을 멈추지도 seatkeep 을 끝내지도 않고 RB_PREPARED 실패
    /// (데몬 산 채 · 호출 0). 뮤턴트 = 검증을 종료 뒤로 되돌리면 정지·종료 호출이 남아 붉음.
    #[cfg(unix)]
    #[test]
    fn rb_prepare_checks_snapshots_before_stopping_or_ending_keepers() {
        for (case, spoil) in [("매니페스트 sha ≠ 저널", 0), ("백업 파일 손상", 1), ("저널 sha 없음", 2)] {
            let (d, mut ops, mut j) = rb_rig(&format!("rbsnap{spoil}"));
            match spoil {
                0 => j.snapshot_manifest_sha256 = j.snapshot_manifest_sha256.replace("state:", "state:00"),
                1 => std::fs::write(d.join("snap/state/files/s.json"), "tampered").unwrap(),
                _ => j.snapshot_manifest_sha256 = String::new(),
            }
            let e = ops.rb_prepare(&j).expect_err(case);
            assert_eq!((e.code, e.step.as_str()), (ErrCode::RollbackBlocked, "RB_PREPARED"), "{case}: {e:?}");
            assert!(d.join("daemon.up").exists(), "{case}: 새 데몬은 산 채");
            assert!(calls(&d).is_empty(), "{case}: 저장·정지·점검·종료 호출 0: {:?}", calls(&d));
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// 정상: 옛 판 입양 모름 → 판정(멈추기 전) → 정지 → `--end-keepers` 끝남 확인 = Ok · 옛 판 입양 앎 = 종료 호출 0.
    #[cfg(unix)]
    #[test]
    fn rb_prepare_ends_keepers_after_stop_only_when_old_unaware() {
        let (d, mut ops, j) = rb_rig("rbok");
        ops.rb_prepare(&j).expect("끝남 확인 = 진행");
        let c = calls(&d);
        let pos = |p: &str| c.iter().position(|l| l.contains(p)).unwrap_or_else(|| panic!("{p} 없음: {c:?}"));
        assert!(pos("oldcysd --adopt-check") < pos("--stop-only") && pos("--stop-only") < pos("cysd --end-keepers"), "순서: {c:?}");
        assert!(!d.join("daemon.up").exists(), "되감기로 넘어감 = 새 데몬 내려간 채");
        let (d2, mut ops2, j2) = rb_rig("rbaware");
        std::fs::write(d2.join("old.aware"), "1").unwrap();
        ops2.rb_prepare(&j2).unwrap();
        assert!(!calls(&d2).iter().any(|l| l.contains("--end-keepers")), "입양 앎 = 종료 0: {:?}", calls(&d2));
        for x in [d, d2] {
            let _ = std::fs::remove_dir_all(&x);
        }
    }

    /// ★codex skt6a-r1 #2 실패 주입: `--end-keepers` 끝남 확인 실패(rc 1 · rc 0 인데 failed 있음 · 출력 해석 불가 · 실행 파일 없음) =
    /// 되감기 진행 금지(RB_PREPARED Err) + 새 판 데몬 복원(rotate 재기동 · daemon.up 다시 있음). 복원도 실패하면 사유에 그대로.
    #[cfg(unix)]
    #[test]
    fn rb_prepare_refuses_rollback_and_restores_daemon_when_end_keepers_unconfirmed() {
        for (case, rc, out) in [
            ("rc 1", "1", r#"{"ended":0,"failed":[{"skid":"a","reason":"end_lock_free"}],"foreign":0}"#),
            ("rc 0 + failed", "0", r#"{"ended":0,"failed":[{"skid":"a","reason":"x"}],"foreign":0}"#),
            ("rc 0 해석 불가", "0", "garbage"),
            ("실행 파일 없음", "rm", ""),
        ] {
            let (d, mut ops, j) = rb_rig(&format!("rbek{}", case.len()));
            std::fs::write(d.join("ek.rc"), rc).unwrap();
            std::fs::write(d.join("ek.out"), out).unwrap();
            if rc == "rm" {
                std::fs::remove_file(d.join("app/Contents/MacOS/cysd")).unwrap();
            }
            let e = ops.rb_prepare(&j).expect_err(case);
            assert_eq!((e.code, e.step.as_str()), (ErrCode::RollbackBlocked, "RB_PREPARED"), "{case}: {e:?}");
            assert!(e.detail.contains("되감기 안 함") && e.detail.contains("새 판 데몬 복원됨"), "{case}: {}", e.detail);
            assert!(d.join("daemon.up").exists(), "{case}: 새 판 데몬 복원");
            let c = calls(&d);
            assert!(c.last().is_some_and(|l| l.starts_with("rotate --skip-drain") && !l.contains("--stop-only")), "{case}: 마지막 = 재기동: {c:?}");
            let _ = std::fs::remove_dir_all(&d);
        }
        let (d, mut ops, j) = rb_rig("rbekrf");
        std::fs::write(d.join("ek.rc"), "1").unwrap();
        std::fs::write(d.join("restart.fail"), "1").unwrap();
        let e = ops.rb_prepare(&j).unwrap_err();
        assert!(e.detail.contains("새 판 데몬 복원 실패"), "복원 실패도 정직하게: {}", e.detail);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★1.1.25(TICKET=cysr-1125-daemon-stop-1223): 멈추지 못했으면 되감지 않는다 — 산 데몬 밑에서 번들과 상태를 갈아 끼우게 된다.
    #[cfg(unix)]
    #[test]
    fn rb_prepare_refuses_rollback_when_the_daemon_did_not_stop() {
        let (d, mut ops, j) = rb_rig("rbstop");
        std::fs::write(d.join("stop.fail"), "1").unwrap();
        let e = ops.rb_prepare(&j).expect_err("멈추기 실패를 버렸다");
        assert_eq!((e.code, e.step.as_str()), (ErrCode::RollbackBlocked, "RB_PREPARED"), "{e:?}");
        assert!(e.detail.contains("되감기 안 함") && e.detail.contains("새 판 데몬 복원됨"), "{}", e.detail);
        let c = calls(&d);
        assert!(!c.iter().any(|l| l.contains("--end-keepers")), "산 데몬의 좌석을 끝내려 했다: {c:?}");
        assert!(d.join("daemon.up").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 새 판 `cys` 가 아예 안 돌아 되감는 것이면 러너 사본(옛 `cys`)이 멈춘다 — 못 도는 판 때문에 되감기가 막히지 않는다.
    #[cfg(unix)]
    #[test]
    fn rb_prepare_stops_with_the_runner_copy_when_the_new_cys_cannot_run() {
        let (d, mut ops, j) = rb_rig("rbnorun");
        std::fs::remove_file(d.join("app/Contents/MacOS/cys")).unwrap();
        ops.rb_prepare(&j).expect("옛 cys 로 멈추고 진행");
        assert!(!d.join("daemon.up").exists(), "데몬이 산 채로 되감기에 들어갔다");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★codex skt6a-r1 #2: rc 3(데몬 잠금 아직 쥠)이 상한(3초)을 넘으면 끝남 확인 실패 = 무한 대기 아님.
    #[cfg(unix)]
    #[test]
    fn rb_prepare_end_keepers_rc3_is_bounded() {
        let (d, mut ops, j) = rb_rig("rbek3");
        std::fs::write(d.join("ek.rc"), "3").unwrap();
        std::fs::write(d.join("ek.out"), r#"{"ended":0,"failed":[],"foreign":0,"refused":"daemon_running"}"#).unwrap();
        let t0 = std::time::Instant::now();
        let e = ops.rb_prepare(&j).unwrap_err();
        assert!(t0.elapsed() < std::time::Duration::from_secs(20), "상한");
        assert!(e.detail.contains("rc Some(3)") && d.join("daemon.up").exists(), "{}", e.detail);
        assert!(calls(&d).iter().filter(|l| l.contains("--end-keepers")).count() >= 2, "rc 3 은 다시 시도");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★codex skt6a-r1 격리 실물(업데이터 되감기 모의): 진짜 `RealOps::rb_prepare` 가 진짜 `cys rotate --txn`·`cysd --end-keepers` 를
    /// 격리 데몬·산 좌석 앞에서 부른다(잠금 = 이 시험이 실제로 쥠 · 정식 자리 = `SKA_RB_ROOT/apps/cysr.app` · 옛 번들 = `.cysr.app.old-1`).
    /// 단독 실행 금지 — `scripts/seatkeep-adopt-e2e.py <bin> rbprep 1` 이 격리 env(CYS_SOCKET·HOME·CYS_UPDATE_STATE_DIR)로 부르고 판정한다.
    /// `SKA_RB_CASE` = ok | snapbad(스냅숏 망가뜨림). 결과 = `RBLIVE {json}` 한 줄.
    #[cfg(unix)]
    #[test]
    #[ignore = "e2e seatkeep-adopt-e2e.py rbprep 전용(격리 데몬·좌석 필요)"]
    fn rb_prepare_live() {
        let root = PathBuf::from(std::env::var("SKA_RB_ROOT").expect("SKA_RB_ROOT"));
        assert!(root.to_string_lossy().starts_with("/private/tmp/ska-rbp-"), "격리 폴더만: {}", root.display());
        // 격리 실물 규칙: 자식 cys 가 붙을 소켓 = 격리 폴더 안(아니면 실사용 데몬을 건드린다 → 즉시 중단).
        assert!(std::env::var("CYS_SOCKET").is_ok_and(|s| Path::new(&s).starts_with(&root)), "CYS_SOCKET 이 격리 폴더 밖");
        let case = std::env::var("SKA_RB_CASE").unwrap_or_default();
        let upd = PathBuf::from(std::env::var(super::super::buildinfo::ENV_STATE_DIR).expect("격리 갱신 폴더"));
        assert!(upd.starts_with(&root), "갱신 폴더 = 격리 폴더 안");
        super::super::ensure_private_dir(&upd).unwrap();
        let g = super::super::lock::acquire(&upd, "runner").expect("갱신 잠금");
        let (st, cr) = (root.join("rb/state"), root.join("rb/cys"));
        for (p, b) in [(st.join("s.json"), "{}"), (cr.join("pack/x.md"), "x")] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        }
        let snap = root.join("rb/snap");
        let _ = std::fs::remove_dir_all(&snap);
        let a = super::super::snapshot::take(&st, &snap.join("state"), &|_| true).unwrap();
        let b = super::super::snapshot::take(&cr, &snap.join("cys"), &RealOps::cys_filter).unwrap();
        let mut j = super::super::journal::Journal::new("fedcba9876543210fedcba9876543210", 2);
        j.snapshot_dir = snap.to_string_lossy().into_owned();
        j.snapshot_manifest_sha256 = format!("state:{a},cys:{b}");
        if case == "snapbad" {
            std::fs::write(snap.join("state/files/s.json"), "tampered").unwrap();
        }
        let app = root.join("apps/cysr.app");
        let env = Env {
            os: Os::Mac,
            update_dir: upd.clone(),
            cys_root: cr.clone(),
            daemon_state_dir: st.clone(),
            canonical_app: app.clone(),
            install_dir: st.clone(),
            channel: "stable".into(),
            old_cys: app.join("Contents/MacOS/cys"),
            rpc: Box::new(|_, _| Err("이 시험은 RPC 를 쓰지 않는다".into())),
            settle_secs: 0,
            dry_run: false,
            counsel_dir: Some(root.join("rb/counsel")),
        };
        let a: crate::update::feed::Asset = serde_json::from_value(json!({"url": "", "size": 0, "sha256": "", "max_unpacked": 0, "target": "x", "release_seq": 9})).unwrap();
        let cand = Candidate { asset: a, version: "1.1.9".into(), release_seq: 9, installed_revoked: false, notes_ko: None, feed_rev: None,
            envelope_sha256: None, envelope_signed_at: None, release_b64: None, release_sig_b64: None };
        let mut ops = RealOps::new(env, g.token().render(), cand, "1.1.8".into());
        ops.canon_override = Some(Canon::New);
        ops.old_bundle_override = Some(root.join("apps/.cysr.app.old-1"));
        let t0 = std::time::Instant::now();
        let r = ops.rb_prepare(&j);
        let v = json!({"case": case, "ok": r.is_ok(), "ms": t0.elapsed().as_millis() as u64,
            "err": r.err().map(|f| json!({"code": format!("{:?}", f.code), "step": f.step, "detail": f.detail}))});
        println!("RBLIVE {v}");
        drop(g);
    }

    /// T6b S7 앞 점검: 막힘 0 + rc 0 만 진행 · 막힘·옛 판(JSON 아님)·rc 어긋남 = S7 실패(옛 바이너리 재기동 + 보류).
    #[test]
    fn seat_adopt_precheck_verdict_table() {
        let v = super::seat_adopt_precheck_verdict;
        assert_eq!(v(Some(0), br#"{"adoptable":1,"blocked":[],"foreign":0,"dead":0}"#, &[]), Ok(vec![]));
        let one = br#"{"blocked":[{"skid":"a-1-0","reason":"core_version_mismatch"}]}"#;
        let e = v(Some(1), one, &[]).unwrap_err();
        assert!(e.starts_with("seat_adopt_precheck_blocked") && e.contains("a-1-0:core_version_mismatch"), "{e}");
        assert_eq!(v(Some(1), one, &["a-1-0".to_string()]), Ok(vec!["a-1-0".to_string()]), "지금 데몬의 미결 = 막힘 아님(skt6 주요 1)");
        assert!(v(Some(2), b"cysd: unknown argument", &[]).unwrap_err().starts_with("seat_adopt_precheck_unreadable"));
        assert!(v(Some(1), br#"{"blocked":[]}"#, &[]).is_err());
    }

    /// 배선 핀(독립 검증 skt6 경미 9 · 뮤턴트 S7·RB 가 살아남았던 자리): 입양 점검 = S6 `confirm` 안(S7 `stop` 에 없음 = 실패해도 옛 데몬
    /// 재기동 길을 안 탐) · 되감기 관리용 종료 = `rb_prepare` 안. 주석 줄은 빼고 본다.
    #[test]
    fn seat_adopt_wiring_pins() {
        let src = include_str!("realops.rs");
        let body = |head: &str| -> String {
            let i = src.find(head).unwrap_or_else(|| panic!("{head} 없음"));
            let rest = &src[i..];
            let end = rest[1..].find("\n    fn ").map(|e| e + 1).unwrap_or(rest.len());
            rest[..end].lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
        };
        assert!(body("    fn confirm(&mut self").contains("self.seat_adopt_precheck(j)?"), "S6 입양 점검 배선이 빠졌다");
        assert!(!body("    fn stop(&mut self").contains("seat_adopt_precheck"), "S7 에 점검이 있으면 막힘 = 옛 데몬 재기동");
        assert!(body("    fn rb_prepare(&mut self").contains("self.end_keepers_confirmed()"), "되감기 전 관리용 종료 배선이 빠졌다");
    }

    use super::*;

    #[test]
    fn seats_from_org_ignores_surface_numbers_and_exited() {
        let org = json!({"surfaces": [
            {"surface_id": 5, "role": "master", "agent": "claude", "registered_session_id": "s1"},
            {"surface_id": 6, "role": "worker-2", "agent": "claude", "registered_session_id": "s2", "exited": true},
        ]});
        let after = json!({"surfaces": [{"surface_id": 91, "role": "master", "agent": "claude", "registered_session_id": "s1"}]});
        assert_eq!(seats_from_org(&org), seats_from_org(&after), "재기동으로 번호가 바뀌어도 같은 좌석");
        // ★2판 C9: dept = 행의 dept(에이전트 이름 아님) · 같은 역할이라도 에이전트가 바뀌면 다른 좌석
        let k = seats_from_org(&json!({"surfaces": [{"role": "worker-1", "dept": "edu", "agent": "claude", "registered_session_id": "s9"}]}));
        let k = k.into_iter().next().unwrap();
        assert_eq!((k.dept.as_str(), k.session_id.as_str()), ("edu", "claude|s9"));
        let codex = json!({"surfaces": [{"surface_id": 5, "role": "master", "agent": "codex", "registered_session_id": "s1"}]});
        assert_ne!(seats_from_org(&org), seats_from_org(&codex), "에이전트 교체 = 다른 좌석");
    }

    /// ★2판 C9: 관측 실패를 통과로 접지 않는다 — doctor 판독 불가 = FAIL 1건 · 이 사용자 cysd 수 = 실측(시험 프로세스엔 0).
    #[cfg(unix)]
    #[test]
    fn observations_fail_closed() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("cys-u2-obs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("fake-cys");
        std::fs::write(&exe, "#!/bin/sh\necho not-json\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut env = crate::update::auto::build_env(d.clone(), "stable");
        env.rpc = Box::new(|_, _| Err("데몬 없음".into()));
        let a: crate::update::feed::Asset = serde_json::from_value(json!({"url": "", "size": 0, "sha256": "", "max_unpacked": 0, "target": "x", "release_seq": 1})).unwrap();
        let cand = Candidate { asset: a, version: String::new(), release_seq: 1, installed_revoked: false, notes_ko: None, feed_rev: None,
            envelope_sha256: None, envelope_signed_at: None, release_b64: None, release_sig_b64: None };
        let ops = RealOps::new(env, "t:1".into(), cand, String::new());
        let obs = ops.doctor_obs(&exe);
        assert_eq!(obs.fail.into_iter().collect::<Vec<_>>(), vec!["doctor_unavailable"]);
        assert!(obs.read.is_none());
        assert_eq!(ops.forbidden_jobs(), vec!["observe_failed"], "schedule.status 판독 불가 = V6 실패");
        let _ = std::fs::remove_dir_all(&d);
    }

    // ── ★1.1.21 V4 기록만(TICKET=cysr-1121-v4 · DESIGN-V4 D5) ─────────────────────────────────────────────────────
    const V4_BUNDLE: &str = include_str!("../../tests/fixtures/update-v4/doctor-bundle.json");
    const V4_BUNDLE_TAMPERED: &str = include_str!("../../tests/fixtures/update-v4/doctor-bundle-tampered.json");
    const V4_RUNNER_TAMPERED: &str = include_str!("../../tests/fixtures/update-v4/doctor-runner-tampered.json");

    /// T1: 실측 견본(VM · `tests/fixtures/update-v4/PROVENANCE.md`) 판독 — 변조 번들 = FAIL 2(app-seal·runtime-seal) · 러너 사본 = FAIL 0·봉인 SKIP ·
    /// 깨끗한 번들 = FAIL 0. 합성: 이름 중복 = 나쁜 상태 우선 · 이름 아닌 항목 건너뜀 · 옛 `checks` 꼴·쓰레기 = 판독 불가. 뮤턴트 U2-V4ITEMS = 적색.
    #[test]
    fn v4_doctor_read_real_samples() {
        let p = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        let t = doctor_read(&p(V4_BUNDLE_TAMPERED)).expect("실제 꼴 items 판독");
        assert_eq!(t.fails().into_iter().collect::<Vec<_>>(), vec!["app-seal", "runtime-seal"]);
        assert!(t.detail["runtime-seal"].starts_with("동봉 런타임 봉인 파손") && t.detail["runtime-seal"].chars().count() <= 120, "{:?}", t.detail);
        assert!(!t.detail.contains_key("pack-version"), "detail = FAIL 항목만");
        assert_eq!(doctor_fails(&p(V4_BUNDLE_TAMPERED)).len(), 2);
        let r = doctor_read(&p(V4_RUNNER_TAMPERED)).unwrap();
        assert!(r.fails().is_empty());
        assert_eq!((r.status["app-seal"].as_str(), r.status["runtime-seal"].as_str()), ("SKIP", "SKIP"), "러너 사본 = 번들 밖 = 봉인 판정 불가");
        let b = doctor_read(&p(V4_BUNDLE)).unwrap();
        assert!(b.fails().is_empty() && b.status["runtime-seal"] == "OK" && b.status.len() >= 15, "{:?}", b.status);
        let dup = json!({"items": [{"name": "x", "status": "FAIL", "detail": "d1"}, {"name": "x", "status": "OK"}, {"name": 5, "status": "FAIL"}, {"status": "FAIL"}, {"name": "y", "status": "warn"}]});
        let d = doctor_read(&dup).unwrap();
        assert_eq!((d.status["x"].as_str(), d.detail["x"].as_str(), d.status["y"].as_str(), d.status.len()), ("FAIL", "d1", "WARN", 2));
        for bad in [json!({"checks": [{"id": "a", "status": "FAIL"}]}), json!({"items": {}}), json!("x"), Value::Null] {
            assert!(doctor_read(&bad).is_none(), "{bad}");
        }
    }

    /// T5: 기록 상한·내구 — 같은 (to_seq, rollback) 덮기 · 최근 10건 · 건당 16개 + omitted · 이스케이프·4바이트 문자 든 긴 값의 직렬화 바이트
    /// 128 KiB 이하 · 배열 아님·손상 = 새로 시작 · 쓰기 불가 폴더 = 패닉 0.
    #[test]
    fn v4_record_bounds_and_durability() {
        let ugly = "\u{1}\"\\𝄞한".repeat(200);
        let names: BTreeSet<String> = (0..40).map(|i| format!("{i:02}{ugly}")).map(|n| clip_chars(&n, 64)).collect();
        let read = DoctorRead {
            status: names.iter().map(|n| (n.clone(), "FAIL".to_string())).collect(),
            detail: names.iter().map(|n| (n.clone(), clip_chars(&ugly, 120))).collect(),
        };
        let post = DoctorObs { fail: read.fails(), read: Some(read) };
        let b0_status: std::collections::BTreeMap<String, String> = [(names.iter().next().unwrap().clone(), "OK".to_string())].into();
        let e = v4_entry(1, "t", false, false, 1, 2, &BTreeSet::new(), Some(&b0_status), &post);
        assert_eq!((e["new_fail"].as_array().unwrap().len(), e["omitted"].as_u64(), e["baseline"].as_str(), e["post"].as_str()), (16, Some(24), Some("read"), Some("read")));
        assert_eq!(e["new_fail"][0]["before"], json!("OK"));
        assert_eq!(e["new_fail"][1]["before"], Value::Null, "기준선에 없는 이름 = null(새 검사)");
        let mut rows = None;
        for seq in 0..25u64 {
            let mut x = e.clone();
            x["to_seq"] = json!(seq);
            rows = Some(Value::Array(v4_merge(rows, x)));
        }
        let rows = rows.unwrap();
        let bytes = serde_json::to_vec(&rows).unwrap().len();
        assert!(bytes <= 128 * 1024 && !rows.as_array().unwrap().is_empty() && rows.as_array().unwrap().len() <= 10, "{bytes}B {}", rows.as_array().unwrap().len());
        assert_eq!(rows.as_array().unwrap().last().unwrap()["to_seq"], json!(24), "최신 건은 남는다");
        // 같은 키 덮기
        let one = v4_merge(Some(json!([e.clone(), {"to_seq": 2, "rollback": true}])), json!({"to_seq": 2, "rollback": false, "at": 9}));
        assert_eq!(one.len(), 2);
        assert_eq!(one.last().unwrap()["at"], json!(9));
        // 손상·배열 아님 = 새로 시작
        for old in [json!({"a": 1}), json!(3), json!([1, "x"])] {
            assert_eq!(v4_merge(Some(old), json!({"to_seq": 1})).len(), 1);
        }
        // 파일 왕복 + 손상 파일 + 쓰기 불가
        let d = std::env::temp_dir().join(format!("cys-v4-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(DOCTOR_V4_FILE), b"{not json").unwrap();
        v4_record(&d, json!({"to_seq": 3, "rollback": false, "new_fail": [], "omitted": 0}));
        let got: Value = serde_json::from_slice(&std::fs::read(d.join(DOCTOR_V4_FILE)).unwrap()).unwrap();
        assert_eq!(got.as_array().unwrap().len(), 1);
        v4_record(&d.join("없는/폴더"), json!({"to_seq": 3}));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// N6: 기록 구간의 패닉은 호출자에게 닿지 않는다.
    #[test]
    fn v4_guarded_swallows_panic() {
        let mut after = false;
        v4_guarded(|| panic!("기록 결함 주입"));
        after = !after;
        assert!(after, "패닉 뒤에도 호출자는 이어진다");
    }

    /// T3 감싼 Ops — 실물 = baseline·start_new·post_verify·start_old·record(`RealOps`) · 대역 = 내려받기·정비·정지·스냅샷·교환·commit·rb_*.
    struct V4Hybrid {
        real: RealOps,
        log: Vec<String>,
        swapped: bool,
        /// commit 대역을 실패시키고 그때 표지 파일을 만든다(롤백 재검사에서 옛 판 doctor 가 FAIL 견본을 내게).
        commit_fail_marker: Option<PathBuf>,
    }

    impl Ops for V4Hybrid {
        fn os(&self) -> Os {
            Os::Win
        }
        fn fetch(&mut self, j: &mut Journal) -> Step {
            j.release_seq = self.real.cand.release_seq;
            j.stage_tree_sha256 = "s".repeat(64);
            Ok(())
        }
        fn drain(&mut self, _: &Journal) -> Step {
            Ok(())
        }
        fn quiesce(&mut self, _: &Journal) -> Step {
            Ok(())
        }
        fn recheck(&mut self, _: &Journal) -> Step {
            // ★1.1.22 이식 확인(TICKET=cysr-1122-v4): 깃발 켬 = B 의 S5 「일정 명령 0」 판정 실물(토큰 비교는 대역) · 꺼짐 = 종전(대역 통과).
            if self.real.n4_relax {
                self.log.push("recheck".into());
                s5_schedule_idle((self.real.env.rpc)("schedule.status", json!({}))).map_err(|e| fail(ErrCode::RotateFailed, "S5", e))?;
            }
            Ok(())
        }
        fn baseline(&mut self, j: &Journal) -> Step {
            self.log.push("baseline".into());
            self.real.baseline(j)
        }
        fn confirm(&mut self, _: &Journal) -> Step {
            // ★1.1.22 이식 확인: 깃발 켬 = B 의 S6 끝 임대 갱신 실물(`lease_renew`) · 꺼짐 = 종전.
            if self.real.n4_relax {
                self.log.push("confirm".into());
                return self.real.lease_renew();
            }
            Ok(())
        }
        fn stop(&mut self, _: &Journal) -> Step {
            Ok(())
        }
        fn snapshot(&mut self, j: &mut Journal) -> Step {
            j.snapshot_dir = "/snap".into();
            j.snapshot_manifest_sha256 = "m".repeat(64);
            Ok(())
        }
        fn commit_check(&mut self, _: &Journal) -> Step {
            Ok(())
        }
        fn canonical(&mut self, _: &Journal) -> Canon {
            if self.swapped {
                Canon::New
            } else {
                Canon::Old
            }
        }
        fn swap(&mut self, _: &mut Journal) -> Step {
            self.swapped = true;
            Ok(())
        }
        fn payload_ok(&mut self, _: &Journal) -> Step {
            Ok(())
        }
        fn start_new(&mut self, j: &Journal) -> Step {
            self.log.push("start_new".into());
            self.real.start_new(j)
        }
        fn post_verify(&mut self, j: &Journal, rollback: bool) -> Step {
            self.log.push(format!("post_verify rollback={rollback}"));
            self.real.post_verify(j, rollback)
        }
        fn commit(&mut self, _: &Journal) -> Step {
            self.log.push("commit".into());
            match &self.commit_fail_marker {
                Some(m) => {
                    std::fs::write(m, "1").unwrap();
                    Err(Fail::new(ErrCode::VerifyFailed, "S11", "결함 주입 commit"))
                }
                None => Ok(()),
            }
        }
        fn release(&mut self, _: &Journal) {}
        fn start_old(&mut self, j: &Journal) -> Step {
            self.log.push("start_old".into());
            self.swapped = false;
            self.real.start_old(j)
        }
        fn rb_prepare(&mut self, _: &Journal) -> Step {
            self.log.push("rb_prepare".into());
            Ok(())
        }
        fn rb_swap(&mut self, _: &Journal) -> Step {
            self.log.push("rb_swap".into());
            Ok(())
        }
        fn rb_restore(&mut self, _: &Journal) -> Step {
            self.log.push("rb_restore".into());
            Ok(())
        }
        fn recover_pack(&mut self, _: &Journal) -> Result<bool, Fail> {
            Ok(false)
        }
        fn reconstruct(&mut self, _: &Attempt) -> Result<bool, Fail> {
            Err(Fail::new(ErrCode::RotateFailed, "test", "대역 밖"))
        }
        fn restart_after_reconstruct(&mut self) -> Step {
            Ok(())
        }
        fn daemon_alive(&mut self) -> bool {
            true
        }
        fn pack_available(&mut self) -> Result<bool, Fail> {
            Ok(false)
        }
        fn pack_prepare(&mut self, _: &mut Journal) -> Step {
            Ok(())
        }
        fn pack_apply(&mut self, _: &Journal) -> Step {
            Ok(())
        }
        fn record(&mut self, j: Option<&Journal>, kind: Kind, f: Option<&Fail>) {
            self.real.record(j, kind, f)
        }
    }

    #[cfg(unix)]
    fn write_pack_id(root: &Path, id: &PackId) {
        let p = root.join("pack");
        std::fs::write(p.join(crate::pack::PACK_EMBED_HASH_FILE), format!("{}\r\n", id.digest)).unwrap();
        std::fs::write(p.join(crate::pack::PACK_VERSION_FILE), format!("{}\n", id.version)).unwrap();
    }

    /// T3 장치: 윈 기판(맥 codesign 실물 회피) · 가짜 `cys` 두 벌 — 옛 판(러너 사본 자리) = 러너 사본 변조 견본(봉인 SKIP · rc 0), 표지가
    /// 있으면 번들 변조 견본(rc 1) · 새 판(설치 폴더 cys.exe) = 번들 변조 견본 + **rc 1**(FAIL 있는 실제 doctor 와 같은 종료 코드).
    #[cfg(unix)]
    fn v4_rig(tag: &str, hq_pid: u32) -> (PathBuf, PathBuf, PathBuf, RealOps) {
        use std::os::unix::fs::PermissionsExt;
        let bi = super::super::buildinfo::build_info();
        let d = std::env::temp_dir().join(format!("cys-v4-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (upd, root, inst) = (d.join("update"), d.join("cys"), d.join("inst"));
        for p in ["pack/lib/x.py", "local/me.md"] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), "v1").unwrap();
        }
        std::fs::create_dir_all(&upd).unwrap();
        std::fs::create_dir_all(&inst).unwrap();
        std::fs::write(d.join("runner.json"), V4_RUNNER_TAMPERED).unwrap();
        std::fs::write(d.join("bundle.json"), V4_BUNDLE_TAMPERED).unwrap();
        let bij = json!({"release_seq": bi.release_seq, "build_id": bi.build_id, "target": bi.target, "features": bi.features});
        let script = |tag: &str, doctor: String| {
            format!("#!/bin/sh\necho \"{tag} $@\" >> '{log}'\ncase \"$1\" in\n  build-info) echo '{bij}';;\n  doctor) {doctor};;\nesac\nexit 0\n", log = d.join("calls.log").display())
        };
        let old = d.join("runner/cys");
        let new = inst.join("cys.exe");
        let marker = d.join("rollback.marker");
        let old_doc = format!("if [ -e '{m}' ]; then cat '{b}'; exit 1; fi; cat '{r}'", m = marker.display(), b = d.join("bundle.json").display(), r = d.join("runner.json").display());
        let new_doc = format!("cat '{}'; exit 1", d.join("bundle.json").display());
        for (exe, tag, doc) in [(&old, "old", old_doc), (&new, "new", new_doc)] {
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(exe, script(tag, doc)).unwrap();
            std::fs::set_permissions(exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mark = super::super::snapshot::sha256_file(&new).unwrap().0;
        let build_id = bi.build_id.clone();
        let env = Env {
            os: Os::Win,
            update_dir: upd.clone(),
            cys_root: root.clone(),
            daemon_state_dir: d.join("state"),
            canonical_app: d.join("app"),
            install_dir: inst.clone(),
            channel: "stable".into(),
            old_cys: old,
            rpc: Box::new(move |m, _| match m {
                "system.identify" => Ok(json!({"daemon_pid": hq_pid, "build_id": build_id})),
                "system.ping" => Ok(json!({})),
                "org.status" => Ok(json!({"surfaces": []})),
                "schedule.status" => Ok(json!({"jobs": []})),
                other => Err(format!("rpc {other}")),
            }),
            settle_secs: 0,
            dry_run: false,
            counsel_dir: Some(d.join("counsel")),
        };
        let a: crate::update::feed::Asset = serde_json::from_value(json!({
            "url": "", "size": 0, "sha256": "", "max_unpacked": 0, "target": bi.target, "release_seq": bi.release_seq, "build_id": bi.build_id,
            "payload_manifest": [{"path": "cys.exe", "size": 1, "sha256": mark}],
        }))
        .unwrap();
        let cand = Candidate { asset: a, version: "9.9.9".into(), release_seq: bi.release_seq, installed_revoked: false, notes_ko: None, feed_rev: None,
            envelope_sha256: None, envelope_signed_at: None, release_b64: None, release_sig_b64: None };
        let mut ops = RealOps::new(env, "t:1".into(), cand, "1.1.20".into());
        // 대역 교체라 팩은 그대로다. 기대값은 판독기와 독립으로 둔다.
        let pk = PackId { version: "1.1.20".into(), digest: "a".repeat(64) };
        write_pack_id(&root, &pk);
        ops.cand.asset.bundled_pack = Some(crate::update::feed::BundledPack { version: pk.version, digest: pk.digest });
        (d, upd, marker, ops)
    }

    /// 옛 판독기는 실제 두 표지를 놓아도 기준선이 비어 새 팩을 거부하고 되돌린 팩도 구별하지 못한다.
    #[cfg(unix)]
    #[test]
    fn cysr_1129_u4_v9_two_packs_and_rollback() {
        let (d, upd, _, mut ops) = v4_rig("u4-swap", 0);
        let j = Journal::new("0123456789abcdef0123456789abcdef", 1);
        let old = PackId { version: "1.1.28".into(), digest: "b".repeat(64) };
        let new = PackId { version: "1.1.29".into(), digest: "c".repeat(64) };
        write_pack_id(&ops.env.cys_root, &old);
        ops.baseline(&j).unwrap();
        // 끊긴 뒤에도 이번 시도에 저장한 옛 팩으로 되돌림을 확인한다.
        let b0: Baseline = serde_json::from_value(attempt_for(&upd, &j.txn_id).unwrap().baseline.unwrap()).unwrap();
        assert_eq!(b0.pack, old);
        let exp = Expect { bundled_pack: new.clone(), ..Default::default() };
        let check = |rollback| {
            let post = Post {
                ping_ok_streak: 3, cysd_procs: 1, user: b0.user.clone(), features: b0.features.clone(),
                pack: ops.pack_id().unwrap(), ..Default::default()
            };
            post_verdict(&b0, &post, &exp, rollback)
        };
        assert_eq!(check(false).unwrap_err().step, "V9");
        // 지문만 새것인 채 끊김 · 같은 판의 다른 지문도 거부.
        std::fs::write(ops.env.cys_root.join("pack").join(crate::pack::PACK_EMBED_HASH_FILE), &new.digest).unwrap();
        assert_eq!(check(false).unwrap_err().step, "V9");
        assert_eq!(check(true).unwrap_err().step, "V9");
        write_pack_id(&ops.env.cys_root, &new);
        check(false).unwrap();
        assert_eq!(check(true).unwrap_err().step, "V9");
        write_pack_id(&ops.env.cys_root, &old);
        check(true).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 옛 판독기는 부재·판독 실패를 빈 값으로 저장해, 빈 기대값이나 옛 빈 기준선과 같다고 통과시킨다.
    #[cfg(unix)]
    #[test]
    fn cysr_1129_u4_v9_missing_or_unreadable() {
        let (d, _, _, mut ops) = v4_rig("u4-missing", 0);
        let j = Journal::new("0123456789abcdef0123456789abcdef", 1);
        let p = ops.env.cys_root.join("pack");
        let version = p.join(crate::pack::PACK_VERSION_FILE);
        let digest = p.join(crate::pack::PACK_EMBED_HASH_FILE);
        for path in [&version, &digest] {
            std::fs::remove_file(path).unwrap();
        }
        for bytes in [None, Some(&b"\xff"[..]), Some(&b" \r\n"[..])] {
            if let Some(b) = bytes {
                std::fs::write(&version, b).unwrap();
                std::fs::write(&digest, b).unwrap();
            }
            assert_eq!(ops.baseline(&j).unwrap_err().step, "S5b");
            let observed = ops.pack_id();
            assert!(observed.is_none());
            let post = Post { ping_ok_streak: 3, cysd_procs: 1, pack: observed.unwrap_or_default(), ..Default::default() };
            for rollback in [false, true] {
                let f = post_verdict(&Baseline::default(), &post, &Expect::default(), rollback).unwrap_err();
                assert_eq!((f.code, f.step.as_str()), (ErrCode::VerifyFailed, "V9"));
            }
        }
        std::fs::write(&version, "1.1.28").unwrap();
        assert!(ops.pack_id().is_none(), "빈 지문은 부재가 아니다");
        std::fs::write(&digest, b"\xff").unwrap();
        assert_eq!(ops.baseline(&j).unwrap_err().step, "S5b");
        // 사용자 글을 미룬 설치(deferred:)도 같은 팩이다 — 되돌린 뒤 옛 판이 붙여도 되돌림 검사가 붉지 않다.
        std::fs::write(&digest, format!("deferred:{}", "d".repeat(64))).unwrap();
        assert_eq!(ops.pack_id().unwrap().digest, "d".repeat(64));
        std::fs::write(&digest, "deferred:").unwrap();
        assert!(ops.pack_id().is_none(), "이름표만 남은 지문은 못 읽은 것");
        std::fs::remove_file(&digest).unwrap();
        ops.baseline(&j).unwrap();
        assert_eq!(ops.b0.unwrap().pack, PackId { version: "1.1.28".into(), digest: String::new() });
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 옛 판정은 판만 있고 지문이 없는 팩을 새 내장 팩의 빈 지문과 같다고 통과시킨다.
    #[test]
    fn cysr_1129_u4_v9_legacy_pack_only_matches_rollback() {
        let pack = PackId { version: "1.1.28".into(), digest: String::new() };
        let b0 = Baseline { pack: pack.clone(), ..Default::default() };
        let exp = Expect { bundled_pack: pack.clone(), ..Default::default() };
        let mut post = Post { ping_ok_streak: 3, cysd_procs: 1, pack, ..Default::default() };
        post_verdict(&b0, &post, &exp, true).unwrap();
        assert_eq!(post_verdict(&b0, &post, &exp, false).unwrap_err().step, "V9");
        post.pack.version = "1.1.29".into();
        assert_eq!(post_verdict(&b0, &post, &exp, true).unwrap_err().step, "V9");
        post.forbidden_jobs.push("observe_failed".into());
        assert_eq!(post_verdict(&b0, &post, &exp, false).unwrap_err().step, "V6");
    }

    fn v4_rows(upd: &Path) -> Vec<Value> {
        serde_json::from_slice::<Value>(&std::fs::read(upd.join(DOCTOR_V4_FILE)).unwrap_or_default()).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
    }

    /// T3(DESIGN-V4 D5 · 해소 판정 「실제 견본으로 V4 차집합이 비지 않는 경우 1건 이상 + 되돌리기 호출 0」): 실 `Runner` + 실 RealOps 판정·기록.
    /// ⓐ 정방향: 기준선(러너 사본 견본 · 봉인 SKIP) → 사후(번들 변조 견본 · rc 1 · FAIL 2) → Done · rb_* 0 · 옛 판 재기동 0 · 기록 1건(before SKIP 2)
    /// ⓑ DONE 진입 직전 죽음 → 복구기 Reverify → Done · 같은 키 덮기 = 1건 · resumed 참
    /// ⓒ commit 실패 → 롤백 → 롤백 재검사(옛 판 doctor 도 FAIL 2)에도 RolledBack(RollbackFailed 아님) · 기록 2건 · 롤백 건 new_fail 2
    /// 뮤턴트 U2-V4BLOCK(옛 막는 판정) = ⓐ 가 롤백으로 끝나 적색 · U2-V4ITEMS(옛 판독) = 기록 baseline/post unavailable 로 적색.
    #[cfg(unix)]
    #[test]
    fn v4_runner_end_to_end_records_and_never_rolls_back() {
        use super::super::runner::{Fault, Outcome, Runner};
        use super::super::journal::State;
        let fake = fake_cysd_bin();
        let mut hq = std::process::Command::new(&fake).arg("60").spawn().unwrap();
        for _ in 0..60 {
            if hq_daemon_count(&json!({"daemon_pid": hq.id()})) == 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(hq_daemon_count(&json!({"daemon_pid": hq.id()})), 1, "가짜 cysd 가 살아 있어야 시험이 성립");
        let txn = "0123456789abcdef0123456789abcdef";
        let rb_calls = |log: &[String]| log.iter().filter(|l| l.starts_with("rb_") || l.as_str() == "start_old").count();

        // ⓐ 정방향
        let (d, upd, _m, real) = v4_rig("fwd", hq.id());
        let mut ops = V4Hybrid { real, log: vec![], swapped: false, commit_fail_marker: None };
        let o = Runner::new(&upd, txn, 1, &mut ops).run();
        assert!(matches!(o, Outcome::Done), "새 FAIL 이 있어도 갱신은 끝까지 간다(기록만): {o:?} · {:?}", ops.log);
        assert_eq!(super::super::journal::read(&upd).journal().unwrap().state, State::Done);
        assert_eq!(rb_calls(&ops.log), 0, "되돌리기 호출 0: {:?}", ops.log);
        let rows = v4_rows(&upd);
        assert_eq!(rows.len(), 1, "{rows:?}");
        let r = &rows[0];
        assert_eq!((r["baseline"].as_str(), r["post"].as_str(), r["rollback"].as_bool(), r["resumed"].as_bool()), (Some("read"), Some("read"), Some(false), Some(false)), "{r}");
        let nf: Vec<(&str, &str)> = r["new_fail"].as_array().unwrap().iter().map(|x| (x["name"].as_str().unwrap(), x["before"].as_str().unwrap_or("null"))).collect();
        assert_eq!(nf, vec![("app-seal", "SKIP"), ("runtime-seal", "SKIP")], "차집합 = 실견본의 봉인 2종 · 기준선 = 판정 불가");
        assert!(r["new_fail"][1]["detail"].as_str().unwrap().starts_with("동봉 런타임 봉인 파손"));
        let c = calls_v4(&d);
        assert!(c.iter().any(|c| c.starts_with("new rotate")) && c.iter().any(|c| c.starts_with("new doctor")) && c.iter().any(|c| c.starts_with("old doctor")), "{c:?}");
        assert!(!c.iter().any(|c| c.starts_with("old rotate")), "옛 판 재기동 0: {c:?}");
        let _ = std::fs::remove_dir_all(&d);

        // ⓑ DONE 진입 직전 죽음 → 복구기 Reverify
        let (d, upd, _m, real) = v4_rig("reverify", hq.id());
        let mut ops = V4Hybrid { real, log: vec![], swapped: false, commit_fail_marker: None };
        let mut r1 = Runner::new(&upd, txn, 1, &mut ops);
        r1.fault = Fault::parse("kill@DONE");
        r1.soft_kill = true;
        assert!(matches!(r1.run(), Outcome::Killed(..)));
        let first = v4_rows(&upd);
        assert_eq!(first.len(), 1);
        let (_d2, _u2, _m2, real2) = v4_rig("reverify-b", hq.id());
        let mut real2 = real2;
        real2.env.update_dir = upd.clone();
        let mut ops2 = V4Hybrid { real: real2, log: vec![], swapped: true, commit_fail_marker: None };
        let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops2);
        rec.soft_kill = true;
        let o = rec.recover();
        assert!(matches!(o, Outcome::Done), "Reverify: {o:?} · {:?}", ops2.log);
        assert_eq!(rb_calls(&ops2.log), 0, "{:?}", ops2.log);
        let rows = v4_rows(&upd);
        assert_eq!(rows.len(), 1, "같은 (to_seq, rollback) = 덮기: {rows:?}");
        assert_eq!(rows[0]["resumed"].as_bool(), Some(true), "기준선을 시도 기록에서 읽음");
        assert_eq!(rows[0]["new_fail"].as_array().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&_d2);

        // ⓒ commit 실패 → 롤백 → 롤백 재검사에도 새 FAIL
        let (d, upd, marker, real) = v4_rig("rb", hq.id());
        let mut ops = V4Hybrid { real, log: vec![], swapped: false, commit_fail_marker: Some(marker) };
        let o = Runner::new(&upd, txn, 1, &mut ops).run();
        assert!(matches!(o, Outcome::RolledBack(_)), "롤백 재검사의 새 FAIL 이 롤백 실패를 만들면 안 됨: {o:?} · {:?}", ops.log);
        let rows = v4_rows(&upd);
        assert_eq!(rows.iter().map(|r| r["rollback"].as_bool().unwrap()).collect::<Vec<_>>(), vec![false, true], "{rows:?}");
        assert_eq!(rows[1]["new_fail"].as_array().unwrap().len(), 2, "롤백 재검사 차집합 비지 않음: {}", rows[1]);
        let _ = std::fs::remove_dir_all(&d);

        let _ = hq.kill();
        let _ = hq.wait();
    }

    /// ★1.1.22 이식 확인(TICKET=cysr-1122-v4 · 브리프 「전문가라면 더 할 것」): B 의 보류 길에서 교체가 일어나지 않은 회차 = V4 기록 없음.
    /// 설계 근거 = DESIGN-V4 3판 「쓰는 시점 = post_verify 의 사후 doctor 바로 다음 · 그 앞에서 끝나면 기록 없음」 · 러너 = S1~S6 실패는 S7 전에
    /// 보류(`runner.rs` early 단계 → `defer`). 감싼 Ops 의 recheck·confirm 이 B 실물 판정(`s5_schedule_idle`·`lease_renew`)을 부른다.
    /// ⓐ S5 일정 명령 실행 중 = 기준선 doctor 도 안 돎 · ⓑ S5 통과 → 기준선 doctor 실측 → S6 임대 갱신 실패(옛 데몬 = renewed 없음) = 보류.
    /// 둘 다 doctor-v4.json 없음 · post_verify 0 · 다음 회차 정방향은 종전대로 1건(같은 갱신 폴더 · 보류가 기록 길을 망가뜨리지 않음).
    #[cfg(unix)]
    #[test]
    fn v4_b_hold_rounds_leave_no_record_1122() {
        use super::super::runner::{Outcome, Runner};
        let fake = fake_cysd_bin();
        let mut hq = std::process::Command::new(&fake).arg("60").spawn().unwrap();
        for _ in 0..60 {
            if hq_daemon_count(&json!({"daemon_pid": hq.id()})) == 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(hq_daemon_count(&json!({"daemon_pid": hq.id()})), 1, "가짜 cysd 가 살아 있어야 시험이 성립");
        let hq_pid = hq.id();
        let txn = "0123456789abcdef0123456789abcdef";
        let bi = super::super::buildinfo::build_info();
        let rpc = move |running: u64, bid: String| -> Rpc {
            Box::new(move |m, _| match m {
                "system.identify" => Ok(json!({"daemon_pid": hq_pid, "build_id": bid})),
                "system.ping" => Ok(json!({})),
                "org.status" => Ok(json!({"surfaces": []})),
                "schedule.status" => Ok(json!({"jobs": [], "running_commands": running, "self_job_pids": [], "group_members": []})),
                // 옛(1.1.21) 데몬 = `renew_gen` 을 몰라 새 정비 세션 토큰으로 답한다(renewed 칸 없음)
                "update.quiesce" => Ok(json!({"txn_id": "t", "gen": 8, "hold_seq": 0, "seats": []})),
                other => Err(format!("rpc {other}")),
            })
        };
        let post_calls = |log: &[String]| log.iter().filter(|l| l.starts_with("post_verify") || l.as_str() == "start_new").count();

        // ⓐ S5 보류
        let (d, upd, _m, mut real) = v4_rig("s5hold", hq_pid);
        real.n4_relax = true;
        real.env.rpc = rpc(1, bi.build_id.clone());
        let mut ops = V4Hybrid { real, log: vec![], swapped: false, commit_fail_marker: None };
        let o = Runner::new(&upd, txn, 1, &mut ops).run();
        match &o {
            Outcome::Deferred(f) => assert!(f.step == "S5" && f.detail.contains("일정 명령 실행 중 1개"), "{f:?}"),
            other => panic!("S5 보류여야 함: {other:?} · {:?}", ops.log),
        }
        assert!(!ops.log.iter().any(|l| l == "baseline") && post_calls(&ops.log) == 0, "{:?}", ops.log);
        assert!(!upd.join(DOCTOR_V4_FILE).exists(), "S5 보류 회차 = 기록 없음");
        assert!(!calls_v4(&d).iter().any(|c| c.contains("doctor")), "기준선 doctor 도 안 돎: {:?}", calls_v4(&d));
        let _ = std::fs::remove_dir_all(&d);

        // ⓑ S6 임대 갱신 실패 보류(기준선 doctor 는 이미 잼)
        let (d, upd, _m, mut real) = v4_rig("s6hold", hq_pid);
        real.n4_relax = true;
        real.env.rpc = rpc(0, bi.build_id.clone());
        real.q1 = Some(super::super::quiesce::Token { txn_id: "t".into(), gen: 7, hold_seq: 0, seats: vec![] });
        let mut ops = V4Hybrid { real, log: vec![], swapped: false, commit_fail_marker: None };
        let o = Runner::new(&upd, txn, 1, &mut ops).run();
        match &o {
            Outcome::Deferred(f) => assert!(f.step == "S6" && f.detail.contains("임대 갱신 실패"), "{f:?}"),
            other => panic!("S6 보류여야 함: {other:?} · {:?}", ops.log),
        }
        assert!(ops.log.iter().any(|l| l == "baseline") && post_calls(&ops.log) == 0, "{:?}", ops.log);
        assert!(calls_v4(&d).iter().any(|c| c.starts_with("old doctor")), "기준선 doctor 는 돌았다: {:?}", calls_v4(&d));
        assert!(!upd.join(DOCTOR_V4_FILE).exists(), "S6 보류 회차 = 기록 없음(기준선만 재고 사후 doctor 없음)");

        // 같은 갱신 폴더의 다음 회차(깃발 꺼짐 = 종전 길) — 정방향 기록 1건이 종전대로 남는다
        let (_d3, _u3, _m3, mut real3) = v4_rig("s6hold-next", hq_pid);
        real3.env.update_dir = upd.clone();
        real3.env.rpc = rpc(0, bi.build_id.clone());
        let mut ops3 = V4Hybrid { real: real3, log: vec![], swapped: false, commit_fail_marker: None };
        let o = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops3).run();
        assert!(matches!(o, Outcome::Done), "{o:?} · {:?}", ops3.log);
        let rows = v4_rows(&upd);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!((rows[0]["baseline"].as_str(), rows[0]["post"].as_str()), (Some("read"), Some("read")), "{}", rows[0]);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&_d3);
        let _ = hq.kill();
        let _ = hq.wait();
    }

    thread_local! {
        /// ★1.1.22 r1 T2: 이 스레드의 `v4_record` 첫 줄에서 패닉 주입(스레드 국소 = 병렬 시험과 안 겹침 · 러너는 같은 스레드에서 돈다).
        pub(super) static V4_RECORD_PANIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// ★1.1.22 r1 T3(TICKET=cysr-1122-v4 · codex 고칠 것 2 · 884 R2/T3): 기준선이 읽히지 않았으면(legacy · unavailable) 사후 판독 불가를
    /// 새 FAIL 로 적지 않는다 — DESIGN-V4 D4 「기준선이 읽혔을 때」 · D4-1 unavailable/legacy = 대조 불가. 머리 칸은 그대로 적는다.
    #[test]
    fn v4_entry_unread_baseline_never_reports_doctor_unavailable_1122() {
        let unavail = DoctorObs { fail: [DOCTOR_UNAVAILABLE.to_string()].into(), read: None };
        let row = |b0_fail: BTreeSet<String>, b0_status: Option<std::collections::BTreeMap<String, String>>, post: &DoctorObs| {
            let e = v4_entry(1, "t", false, true, 1, 2, &b0_fail, b0_status.as_ref(), post);
            let names: Vec<String> = e["new_fail"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap().to_string()).collect();
            (e["baseline"].as_str().unwrap().to_string(), e["post"].as_str().unwrap().to_string(), names, e["omitted"].as_u64())
        };
        // legacy(status 없음 · doctor_unavailable 없음) ∧ 사후 불가 = 새 FAIL 0(고치기 전 = [doctor_unavailable])
        assert_eq!(row(BTreeSet::new(), None, &unavail), ("legacy".into(), "unavailable".into(), vec![], Some(0)));
        // legacy 의 옛 FAIL 집합이 비어 있지 않아도 같음
        assert_eq!(row(["x".to_string()].into(), None, &unavail), ("legacy".into(), "unavailable".into(), vec![], Some(0)));
        // unavailable ∧ 사후 불가 = 새 FAIL 0(D4-1 대조 불가)
        assert_eq!(row([DOCTOR_UNAVAILABLE.to_string()].into(), None, &unavail), ("unavailable".into(), "unavailable".into(), vec![], Some(0)));
        // 대조군: 기준선 read ∧ 사후 불가 = doctor_unavailable 을 그대로 적는다(D4 「기준선이 읽혔을 때」)
        assert_eq!(row(BTreeSet::new(), Some(Default::default()), &unavail), ("read".into(), "unavailable".into(), vec![DOCTOR_UNAVAILABLE.to_string()], Some(0)));
        // 대조군: legacy ∧ 사후 read = 사후 FAIL 은 그대로(before null)
        let mut r = DoctorRead::default();
        r.status.insert("app-seal".into(), "FAIL".into());
        let post = DoctorObs { fail: r.fails(), read: Some(r) };
        assert_eq!(row(BTreeSet::new(), None, &post), ("legacy".into(), "read".into(), vec!["app-seal".to_string()], Some(0)));
    }

    /// 정방향 1회(T3 장치 · 실 Runner) — `prep(d, upd)` 로 입력을 바꾼 뒤 돌린다. 결과 = (Outcome, 단계 기록, 저널 상태, 기록 행).
    #[cfg(unix)]
    fn v4_fwd_run(tag: &str, hq_pid: u32, prep: impl FnOnce(&Path, &Path)) -> (super::super::runner::Outcome, Vec<String>, super::super::journal::State, Vec<Value>) {
        use super::super::runner::Runner;
        let (d, upd, _m, real) = v4_rig(tag, hq_pid);
        prep(&d, &upd);
        let mut ops = V4Hybrid { real, log: vec![], swapped: false, commit_fail_marker: None };
        let o = Runner::new(&upd, "0123456789abcdef0123456789abcdef", 1, &mut ops).run();
        let st = super::super::journal::read(&upd).journal().unwrap().state;
        let rows = v4_rows(&upd);
        let _ = std::fs::remove_dir_all(&d);
        (o, ops.log, st, rows)
    }

    #[cfg(unix)]
    fn v4_spawn_hq() -> std::process::Child {
        let hq = std::process::Command::new(fake_cysd_bin()).arg("60").spawn().unwrap();
        for _ in 0..60 {
            if hq_daemon_count(&json!({"daemon_pid": hq.id()})) == 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(hq_daemon_count(&json!({"daemon_pid": hq.id()})), 1, "가짜 cysd 가 살아 있어야 시험이 성립");
        hq
    }

    /// ★1.1.22 r1 T1(884 T1 · 뮤턴트 ⓔ): 65자 이상 이름이 기준선 OK · 사후 FAIL — 기준선·사후가 같은 64자 자르기를 지나야 before = OK.
    /// 한쪽만 자르면(ⓔ) 사후 이름이 기준선 지도에 없어 before = null · 이름 길이 > 64 로 붉다.
    #[cfg(unix)]
    #[test]
    fn v4_long_name_clipped_same_on_both_sides_1122() {
        use super::super::journal::State;
        use super::super::runner::Outcome;
        let mut hq = v4_spawn_hq();
        let long = format!("long-check-{}", "가".repeat(60)); // 71자
        let doc = |st: &str| json!({"items": [{"name": long, "status": st, "detail": "긴 이름 검사"}], "summary": {}}).to_string();
        let (ok_doc, fail_doc) = (doc("OK"), doc("FAIL"));
        let (o, log, st, rows) = v4_fwd_run("long", hq.id(), |d, _| {
            std::fs::write(d.join("runner.json"), &ok_doc).unwrap();
            std::fs::write(d.join("bundle.json"), &fail_doc).unwrap();
        });
        assert!(matches!(o, Outcome::Done) && st == State::Done, "{o:?} · {log:?}");
        assert_eq!(rows.len(), 1, "{rows:?}");
        let nf = rows[0]["new_fail"].as_array().unwrap();
        assert_eq!(nf.len(), 1, "{}", rows[0]);
        assert_eq!(nf[0]["name"].as_str().unwrap().chars().count(), V4_NAME_CHARS, "{}", rows[0]);
        assert_eq!(nf[0]["before"], json!("OK"), "기준선·사후 같은 자르기 = 있던 검사가 FAIL 로: {}", rows[0]);
        let _ = hq.kill();
        let _ = hq.wait();
    }

    /// ★1.1.22 r1 T2(884 T2 · 계약 2 「기록 길 고장은 갱신 결과를 못 바꾼다」 의 실 Runner 그물): 기록 자리가 폴더 · 사후 doctor 깨진 출력 ·
    /// 기록 안 패닉 — 셋 다 Done · 저널 Done · 되돌리기 호출 0.
    #[cfg(unix)]
    #[test]
    fn v4_record_path_faults_never_change_runner_outcome_1122() {
        use super::super::journal::State;
        use super::super::runner::Outcome;
        let mut hq = v4_spawn_hq();
        let rb = |log: &[String]| log.iter().filter(|l| l.starts_with("rb_") || l.as_str() == "start_old").count();
        // ⓐ 기록 자리가 폴더(쓰기 실패)
        let (o, log, st, rows) = v4_fwd_run("recdir", hq.id(), |_, upd| std::fs::create_dir_all(upd.join(DOCTOR_V4_FILE).join("x")).unwrap());
        assert!(matches!(o, Outcome::Done) && st == State::Done && rb(&log) == 0, "rec_is_dir: {o:?} · {log:?}");
        assert!(rows.is_empty(), "폴더 자리 = 기록 없음: {rows:?}");
        // ⓑ 사후 doctor 깨진 출력(rc 1)
        let (o, log, st, rows) = v4_fwd_run("postgarbage", hq.id(), |d, _| std::fs::write(d.join("bundle.json"), "{not json").unwrap());
        assert!(matches!(o, Outcome::Done) && st == State::Done && rb(&log) == 0, "post_garbage: {o:?} · {log:?}");
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!((rows[0]["baseline"].as_str(), rows[0]["post"].as_str()), (Some("read"), Some("unavailable")), "{}", rows[0]);
        assert_eq!(rows[0]["new_fail"][0]["name"], json!(DOCTOR_UNAVAILABLE), "기준선이 읽혔으면 사후 불가를 적는다: {}", rows[0]);
        // ⓒ 기록 안 패닉(가드가 삼킴)
        V4_RECORD_PANIC.with(|c| c.set(true));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| v4_fwd_run("recpanic", hq.id(), |_, _| {})));
        V4_RECORD_PANIC.with(|c| c.set(false));
        let (o, log, st, rows) = r.expect("기록 안 패닉이 가드 밖으로 샘");
        assert!(matches!(o, Outcome::Done) && st == State::Done && rb(&log) == 0, "rec_panic: {o:?} · {log:?}");
        assert!(rows.is_empty(), "패닉 = 기록만 건너뜀: {rows:?}");
        let _ = hq.kill();
        let _ = hq.wait();
    }

    /// ★1.1.22 r1 T5(codex 고칠 것 1 · 884 G1): 표준 오류가 읽는 쪽이 닫힌 파이프(EPIPE)여도 V4 진단 줄이 가드 밖으로 패닉하지 않고
    /// 실 Runner 회차는 Done · 되돌리기 0. 시험 프로세스의 fd 2 를 바꾸면 병렬 시험과 겹치므로 **같은 시험 바이너리를 자식으로 다시 띄워**
    /// 자식의 표준 오류만 끊긴 파이프로 준다(`--nocapture` = 시험 틀의 출력 가로채기 없이 실제 fd 2 에 씀).
    #[cfg(unix)]
    #[test]
    fn v4_stderr_epipe_never_escapes_guard_1122() {
        use std::os::fd::{FromRawFd, OwnedFd};
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        unsafe { libc::close(fds[0]) }; // 읽는 쪽을 먼저 닫는다 = 자식의 모든 표준 오류 쓰기 = EPIPE
        let w = unsafe { OwnedFd::from_raw_fd(fds[1]) };
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "update::realops::tests::v4_epipe_child_1122", "--nocapture", "--test-threads=1"])
            .env("CYS_V4_EPIPE_CHILD", "1")
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::from(w))
            .output()
            .unwrap();
        let so = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && so.contains("test result: ok. 1 passed"), "자식(표준 오류 = EPIPE) 실패: {:?}\n{so}", out.status);
        assert!(so.contains("EPIPE 자식 단언 끝"), "자식이 실제 시나리오를 돌지 않음(env 전달 실패?):\n{so}");
    }

    /// T5 의 자식 몸통 — 부모가 `CYS_V4_EPIPE_CHILD=1` 로 띄울 때만 돈다(그 밖 = 즉시 통과).
    #[cfg(unix)]
    #[test]
    fn v4_epipe_child_1122() {
        use super::super::journal::State;
        use super::super::runner::Outcome;
        if std::env::var("CYS_V4_EPIPE_CHILD").as_deref() != Ok("1") {
            return;
        }
        // ① 단위: 기록 줄(새 FAIL 1건)·가드 줄(기록 안 패닉) 모두 표준 오류 EPIPE 에서 가드 밖으로 안 샘
        let d = std::env::temp_dir().join(format!("cys-v4-epipe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let e = json!({"to_seq": 1, "rollback": false, "new_fail": [{"name": "app-seal", "before": "SKIP", "detail": ""}], "omitted": 0});
        assert!(std::panic::catch_unwind(|| v4_guarded(|| v4_record(&d, e.clone()))).is_ok(), "기록 줄 EPIPE 가 샘");
        V4_RECORD_PANIC.with(|c| c.set(true));
        let r = std::panic::catch_unwind(|| v4_guarded(|| v4_record(&d, e.clone())));
        V4_RECORD_PANIC.with(|c| c.set(false));
        assert!(r.is_ok(), "가드 진단 줄 EPIPE 가 샘");
        let _ = std::fs::remove_dir_all(&d);
        // ② 실 Runner: 새 FAIL 2건(표준 오류 1줄을 쓰는 길) 회차 = Done · 되돌리기 0
        let mut hq = v4_spawn_hq();
        let (o, log, st, rows) = v4_fwd_run("epipe", hq.id(), |_, _| {});
        let _ = hq.kill();
        let _ = hq.wait();
        assert!(matches!(o, Outcome::Done) && st == State::Done, "{o:?} · {log:?}");
        assert_eq!(log.iter().filter(|l| l.starts_with("rb_") || l.as_str() == "start_old").count(), 0, "{log:?}");
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0]["new_fail"].as_array().unwrap().len(), 2, "표준 오류 줄을 쓰는 길을 실제로 지남: {}", rows[0]);
        println!("EPIPE 자식 단언 끝");
    }

    fn calls_v4(d: &Path) -> Vec<String> {
        std::fs::read_to_string(d.join("calls.log")).unwrap_or_default().lines().map(str::to_string).collect()
    }

    #[test]
    fn doctor_fail_set_and_cys_filter() {
        let v = json!({"items": [{"name": "a", "status": "FAIL"}, {"name": "b", "status": "OK"}, {"name": "c", "status": "fail"}]});
        assert_eq!(doctor_fails(&v).into_iter().collect::<Vec<_>>(), vec!["a", "c"]);
        for yes in ["pack/agents.json", "pack-dept-edu/x", ".pack-tmp/y", "local/a", ".pending-restore", ".pack-accepted.json"] {
            assert!(RealOps::cys_filter(yes), "{yes}");
        }
        for no in ["claude/x", "update/journal.json", "state/x", "round/a"] {
            assert!(!RealOps::cys_filter(no), "{no}");
        }
    }

    /// ★2판 C14: PACK_APPLY 중 죽음(사용자 파일이 바뀌고 새 사용자 파일이 생김) → 복구 = 사용자 트리 해시 대조 → 사본으로 사용자 경로만
    /// 복원(팩 본문 무접촉 · 새 사용자 파일 격리) → 해시 일치 · 저널 PACK_APPLY 고정값 · 성공 종결 = PACK_DONE + 사본 정리.
    #[test]
    fn pack_txn_pins_user_tree_and_recovery_restores_it() {
        let d = std::env::temp_dir().join(format!("cys-u2-packtxn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (upd, root) = (d.join("update"), d.join("cys"));
        for (p, b) in [("local/me.md", "mine"), ("pack/soul.md", "S"), ("pack/agents.json", r#"{"agents":{}}"#), ("pack/lib/x.py", "v1")] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), b).unwrap();
        }
        let want = verify::user_tree_digest(&root).unwrap();
        pack_txn_begin(&upd, "1111111111111111111111111111111a", 1, &root).unwrap();
        let j = super::super::journal::read(&upd).journal().cloned().unwrap();
        assert_eq!((j.state, j.stage_tree_sha256.as_str()), (super::super::journal::State::PackApply, want.as_str()));
        assert!(pack_txn_begin(&upd, "2222222222222222222222222222222b", 2, &root).unwrap_err().contains("복구 대기"), "비종결 저널 위 새 팩 트랜잭션 거부");
        // 도중 죽음: 사용자 파일 덮임 · 새 사용자 파일 · 팩 본문 변경
        std::fs::write(root.join("local/me.md"), "clobbered").unwrap();
        std::fs::write(root.join("local/new.md"), "n").unwrap();
        std::fs::write(root.join("pack/lib/x.py"), "v2").unwrap();
        pack_user_tree_restore(&root, &j.stage_tree_sha256, Path::new(&j.snapshot_dir), &d.join("q")).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("local/me.md")).unwrap(), "mine");
        assert!(!root.join("local/new.md").exists() && d.join("q/local/new.md").exists(), "새 사용자 파일 = 격리");
        assert_eq!(std::fs::read_to_string(root.join("pack/lib/x.py")).unwrap(), "v2", "팩 본문 = 팩 저널 몫(무접촉)");
        assert!(pack_user_tree_restore(&root, "", Path::new(&j.snapshot_dir), &d.join("q")).is_err(), "고정값 없음 = 실패");
        pack_txn_end(&upd, "1111111111111111111111111111111a", 1).unwrap();
        assert_eq!(super::super::journal::read(&upd).journal().unwrap().state, super::super::journal::State::PackDone);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 이름이 `cysd` 인 오래 사는 가짜 프로세스용 바이너리 — `/bin/sleep` 사본은 플랫폼 서명이라 이 맥에서 실행 즉시 SIGKILL(rc 137 · 3판 V2
    /// 시험은 좀비의 이름을 보고 통과하던 경주였다) → 사본을 ad-hoc 재서명한다.
    /// ★TICKET=cysr-test-gatekeeper-crash-1118: 시험마다 새로 만들어 실행 → 지우던 것을 고정 자리 1회로 — `target/<profile>/cys-test-fixtures/
    /// fake-cysd/cysd`(용도별 고정 이름) 에 없을 때만 임시 이름에 복사·서명 → rename 으로 놓고 재사용 · 지우지 않는다(새 Mach-O 실행 → 삭제 =
    /// syspolicyd 검사 도중 파일 소실 충돌 후보). 호출자는 돌려받은 경로를 실행한다.
    #[cfg(unix)]
    pub(crate) fn fake_cysd_bin() -> PathBuf {
        static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        BIN.get_or_init(|| {
            let exe = std::env::current_exe().expect("시험 실행 파일 경로");
            let deps = exe.parent().expect("deps");
            let profile = if deps.file_name().map(|n| n == "deps").unwrap_or(false) { deps.parent().expect("profile") } else { deps };
            let dir = profile.join("cys-test-fixtures/fake-cysd");
            std::fs::create_dir_all(&dir).unwrap();
            let p = dir.join("cysd");
            if !p.is_file() {
                let tmp = dir.join(format!("cysd.part-{}", std::process::id()));
                std::fs::copy("/bin/sleep", &tmp).unwrap();
                #[cfg(target_os = "macos")]
                {
                    let o = std::process::Command::new("/usr/bin/codesign").args(["-s", "-", "-f"]).arg(&tmp).output().unwrap();
                    assert!(o.status.success(), "ad-hoc 재서명 실패");
                }
                std::fs::rename(&tmp, &p).unwrap();
            }
            p
        })
        .clone()
    }

    /// ★1.1.11 S10 rc 표: 끝까지 돈 rotate 의 25 = 성공 쪽(rc 는 V3 재료로 남는다) · 0 = 성공 · 그 밖 = 실패 · `--stop-only` 는 25 도 실패(그 길에 그런 rc 없음).
    #[cfg(unix)]
    #[test]
    fn rotate_rc_table_at_s10_and_s7() {
        use std::os::unix::fs::PermissionsExt;
        let (d, _upd, _root, mut ops) = recon_rig("rctable");
        let exe = d.join("rc-cys");
        for (rc, stop_only, ok) in [(0, false, true), (25, false, true), (21, false, false), (22, false, false), (23, false, false), (24, false, false), (26, false, false), (1, false, false), (0, true, true), (25, true, false)] {
            std::fs::write(&exe, format!("#!/bin/sh\nexit {rc}\n")).unwrap();
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
            ops.last_rotate_rc = None;
            assert_eq!(ops.rotate(&exe, stop_only).is_ok(), ok, "rc {rc} stop_only {stop_only}");
            assert_eq!(ops.last_rotate_rc, if stop_only { None } else { Some(rc) });
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★1.1.22(cysr-1122-gates · 안 A): S5 「지금 도는 일정 명령 0」 — 표 + RealOps 재확인 길(토큰 같음 · 명령 1 = S5 실패 · 0 = 통과 · 모름 = 실패).
    /// 실패 뒤 되감김(정비 모드 해제·스테이지 삭제·옛 데몬) = 기존 `runner::tests::early_failure_defers_and_s7_failure_restarts_old_daemon`.
    #[cfg(unix)]
    #[test]
    fn s5_recheck_requires_no_running_schedule_commands_1122() {
        let g = |rc: Value, gm: Value| json!({"jobs": [], "running_commands": rc, "self_job_pids": [], "group_members": gm});
        assert_eq!(s5_schedule_idle(Ok(g(json!(0), json!([])))), Ok(()));
        assert_eq!(s5_schedule_idle(Ok(g(json!(2), json!([])))), Err("일정 명령 실행 중 2개".into()));
        // ★A: 묶음 안 떼어 낸 손자(기록 0) = 실패 · pid·이름이 사유(장부)에 남음.
        let r = s5_schedule_idle(Ok(g(json!(0), json!([{"pid": 4242, "ppid": 1, "name": "sleep"}]))));
        assert_eq!(r, Err("일정 명령 실행 중 1개 · 데몬 묶음 안 프로세스 1개(4242 sleep)".into()));
        for v in [Ok(json!({"jobs": []})), Ok(g(Value::Null, json!([]))), Ok(g(json!("0"), json!([]))), Ok(json!({"running_commands": 0})),
                  Ok(g(json!(0), Value::Null)), Ok(g(json!(0), json!([{"pid": 1}]))), Err("데몬 없음".to_string())] {
            assert!(s5_schedule_idle(v.clone()).is_err(), "모름 = 실패: {v:?}");
        }
        let tok = json!({"txn_id": "t", "gen": 1, "hold_seq": 0, "seats": []});
        for (running, ok) in [(json!(0), true), (json!(1), false), (serde_json::Value::Null, false)] {
            let (d, upd, _root, mut ops) = recon_rig("s5run");
            let (tok2, r2) = (tok.clone(), running.clone());
            ops.env.rpc = Box::new(move |m, _| match m {
                "update.seat_token" => Ok(tok2.clone()),
                "schedule.status" => Ok(json!({"jobs": [], "running_commands": r2.clone(), "self_job_pids": [], "group_members": []})),
                other => Err(format!("rpc {other}")),
            });
            ops.q1 = Some(serde_json::from_value(tok.clone()).unwrap());
            ops.n4_relax = true; // ★§13-9: 이 새 확인은 깃발 켬 러너에만(꺼짐 = flag_off_runner_rpcs_like_1121_1122)
            let r = ops.recheck(&super::super::journal::Journal::new("0123456789abcdef0123456789abcdef", 1));
            assert_eq!(r.is_ok(), ok, "running_commands={running}: {r:?}");
            if let Err(f) = r {
                assert_eq!(f.step, "S5");
                // ★검증 804 m1: 러너는 S5 실패를 보류(Deferred)로 기록 — 백오프·4회 포기 칸(failures)을 만들지 않는다(notify.rs:117).
                ops.record(None, Kind::Deferred, Some(&f));
                let st: Value = serde_json::from_slice(&std::fs::read(upd.join(super::super::notify::STATE_FILE)).unwrap()).unwrap();
                assert!(st["last_defer"]["detail"].as_str().unwrap_or("").contains("일정 명령"), "{st}");
                assert!(st.get("failures").map_or(true, |f| f.as_object().is_some_and(|o| o.is_empty())), "보류가 실패로 셈: {st}");
            }
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// ★1.1.22 R3-4: S6 끝 임대 갱신 — S5 토큰 세대로 `update.quiesce{renew_gen}` · 잃음(RPC 오류) = S6 실패(보류 · 실패 횟수 안 셈) · 토큰 없음 = 실패 ·
    /// confirm 의 마지막 줄이 갱신(배선 핀). 뮤턴트 G21 = 갱신 건너뜀.
    #[cfg(unix)]
    #[test]
    fn lease_renew_at_s6_end_1122() {
        let tok = json!({"txn_id": "t", "gen": 7, "hold_seq": 0, "seats": []});
        for (reply_ok, ok) in [(true, true), (false, false)] {
            let (d, _upd, _root, mut ops) = recon_rig("lease");
            let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
            let s2 = seen.clone();
            ops.env.rpc = Box::new(move |m, p| {
                s2.lock().unwrap().push(json!({"m": m, "p": p}));
                if reply_ok { Ok(json!({"renewed": true})) } else { Err("quiesce_lost".into()) }
            });
            ops.q1 = Some(serde_json::from_value(tok.clone()).unwrap());
            ops.n4_relax = true; // ★§13-9: 갱신은 깃발 켬 러너에만
            let r = ops.lease_renew();
            assert_eq!(r.is_ok(), ok, "{r:?}");
            if let Err(f) = &r {
                assert_eq!(f.step, "S6");
            }
            let calls = seen.lock().unwrap().clone();
            assert_eq!(calls.len(), 1);
            assert_eq!((calls[0]["m"].as_str(), calls[0]["p"]["renew_gen"].as_u64()), (Some("update.quiesce"), Some(7)), "S5 세대로 갱신");
            ops.q1 = None;
            assert!(ops.lease_renew().is_err(), "토큰 없음 = 실패");
            let _ = std::fs::remove_dir_all(&d);
        }
        // ★codex s5-1R Q2: S5 뒤 데몬이 1.1.21 판으로 바뀐 꼴 — `renew_gen` 을 모르는 데몬은 새 정비 세션 토큰으로 「성공」 응답 = 갱신 아님 = S6 실패.
        for reply in [json!({"txn_id": "t", "gen": 8, "hold_seq": 0, "seats": []}), json!({}), json!({"renewed": "true"}), Value::Null] {
            let (d, _upd, _root, mut ops) = recon_rig("lease-old");
            let r2 = reply.clone();
            ops.env.rpc = Box::new(move |_, _| Ok(r2.clone()));
            ops.q1 = Some(serde_json::from_value(tok.clone()).unwrap());
            ops.n4_relax = true;
            let r = ops.lease_renew();
            assert!(r.as_ref().is_err_and(|f| f.step == "S6"), "갱신 모르는 응답 {reply} = S6 실패: {r:?}");
            let _ = std::fs::remove_dir_all(&d);
        }
        let src = include_str!("realops.rs");
        let c = &src[src.find("    fn confirm(&mut self, j: &Journal) -> Step {").unwrap()..];
        let c = &c[..c.find("\n    }\n").unwrap()];
        assert!(c.trim_end().ends_with("self.lease_renew()"), "S6 끝 = 임대 갱신(S7 직전)");
    }

    /// ★1.1.22 §13-9(cysr-1122-gates-s5-1203 · 808 발견): 깃발 꺼짐 러너(기본 · `RealOps::new`)의 S5·S6 = 1.1.21 과 **같은 입력에 같은 결과·같은 RPC 열** —
    /// S5 = `update.seat_token` 만(토큰 같음 = 통과 · 다름 = 그 사유) · 데몬이 `schedule.status` 에 칸을 안 싣든(꺼짐 데몬·1.1.21 데몬) RPC 가
    /// 실패하든 결과 무관 · S6 끝 = 갱신 RPC 0(S5 토큰 없어도 통과 = 1.1.21 confirm 끝 `Ok(())`). 켬 = 새 확인(모름 = 실패 = G9 보호 유지).
    /// 뮤턴트 G30(S5 깃발 무시) · G31(S6 깃발 무시) = 붉음.
    #[cfg(unix)]
    #[test]
    fn flag_off_runner_rpcs_like_1121_1122() {
        let tok = json!({"txn_id": "t", "gen": 3, "hold_seq": 0, "seats": []});
        let other = json!({"txn_id": "t", "gen": 3, "hold_seq": 1, "seats": []});
        let j = super::super::journal::Journal::new("0123456789abcdef0123456789abcdef", 1);
        // schedule.status 응답 꼴: 꺼짐 데몬·1.1.21 데몬(칸 없음) · RPC 실패 · 켬 데몬 0 · 켬 데몬 실행 중 1
        let shapes: [Result<Value, String>; 4] = [
            Ok(json!({"jobs": []})),
            Err("rpc 실패".into()),
            Ok(json!({"jobs": [], "running_commands": 0, "self_job_pids": [], "group_members": []})),
            Ok(json!({"jobs": [], "running_commands": 1, "self_job_pids": [], "group_members": []})),
        ];
        for (relax, same_tok) in [(false, true), (false, false), (true, true), (true, false)] {
            for (i, st) in shapes.iter().enumerate() {
                let (d, _upd, _root, mut ops) = recon_rig("s5off");
                let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
                let (s2, t2, st2) = (seen.clone(), if same_tok { tok.clone() } else { other.clone() }, st.clone());
                ops.env.rpc = Box::new(move |m, _| {
                    s2.lock().unwrap().push(m.to_string());
                    match m {
                        "update.seat_token" => Ok(t2.clone()),
                        "schedule.status" => st2.clone(),
                        _ => Ok(json!({"renewed": true})),
                    }
                });
                ops.n4_relax = relax;
                ops.q1 = Some(serde_json::from_value(tok.clone()).unwrap());
                let r = ops.recheck(&j);
                let calls = seen.lock().unwrap().clone();
                if !relax {
                    // 1.1.21: 토큰 같음 = 통과 · 다름 = 실패(S5) — schedule.status 꼴과 무관 · RPC = seat_token 하나
                    assert_eq!(r.is_ok(), same_tok, "꺼짐 · 꼴 {i} · 토큰 같음={same_tok}: {r:?}");
                    assert_eq!(calls, vec!["update.seat_token".to_string()], "꺼짐 = 1.1.21 RPC 열(꼴 {i})");
                } else if same_tok {
                    assert_eq!(r.is_ok(), i == 2, "켬 · 꼴 {i}: 0 만 통과 · 칸 없음·실패·실행 중 = 실패: {r:?}");
                    assert_eq!(calls, vec!["update.seat_token".to_string(), "schedule.status".to_string()], "켬 = 새 확인");
                } else {
                    assert!(r.is_err(), "켬 · 토큰 다름 = 실패");
                }
                // S6 끝 임대 갱신: 꺼짐 = RPC 0 · S5 토큰 없어도 통과(1.1.21) / 켬 = update.quiesce{renew_gen}
                seen.lock().unwrap().clear();
                ops.q1 = None;
                let r6 = ops.lease_renew();
                let calls6 = seen.lock().unwrap().clone();
                if relax {
                    assert!(r6.is_err(), "켬 + 토큰 없음 = 실패");
                    ops.q1 = Some(serde_json::from_value(tok.clone()).unwrap());
                    assert!(ops.lease_renew().is_ok());
                    assert_eq!(seen.lock().unwrap().clone(), vec!["update.quiesce".to_string()], "켬 = 갱신 RPC");
                } else {
                    assert!(r6.is_ok() && calls6.is_empty(), "꺼짐 = 갱신 RPC 0 · 통과: {r6:?} {calls6:?}");
                }
                let _ = std::fs::remove_dir_all(&d);
            }
        }
        let (d, _upd, _root, ops) = recon_rig("s5new");
        assert!(!RealOps::new(ops.env, String::new(), ops.cand, String::new()).n4_relax, "기본 = 꺼짐(1.1.21 길 · 복구기·팩 단독·시험 틀)");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 재구성 종단 시험 틀: 격리 갱신 폴더·`~/.cys`·가짜 `cys`(인자를 기록하고 rc 0) · 상담소 = 격리. ★5판: 본부 데몬 = `<d>/daemon.up`
    /// 파일(있음 = 살아 있음 · 처음엔 있음) — 가짜 `cys rotate --stop-only` 가 지우고 `rotate`(재기동)가 만든다 · `system.identify` 가 그것을 본다.
    #[cfg(unix)]
    pub(crate) fn recon_rig(tag: &str) -> (PathBuf, PathBuf, PathBuf, RealOps) {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("cys-u2-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (upd, root) = (d.join("update"), d.join("cys"));
        for (p, b) in [("pack/lib/x.py", "v1"), ("pack/MASTER_DIRECTIVE.md", "D1"), ("local/me.md", "mine"), ("update/app-notify.json", "N0")] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), b).unwrap();
        }
        std::fs::create_dir_all(&upd).unwrap();
        let log = d.join("calls.log");
        let up = d.join("daemon.up");
        std::fs::write(&up, "1").unwrap();
        let script = format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\ncase \"$*\" in\n  *--stop-only*) [ -e '{d}/stop.fail' ] && exit 21; rm -f '{up}';;\n  rotate*) [ -e '{d}/restart.fail' ] && exit 1; touch '{up}';;\nesac\nexit 0\n",
            log.display(),
            up = up.display(),
            d = d.display()
        );
        let old_cys = d.join("old/cys");
        let new_cys = d.join("app/Contents/MacOS/cys");
        for exe in [&old_cys, &new_cys] {
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(exe, &script).unwrap();
            std::fs::set_permissions(exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let env = Env {
            os: Os::Mac,
            update_dir: upd.clone(),
            cys_root: root.clone(),
            daemon_state_dir: d.join("state"),
            canonical_app: d.join("app"),
            install_dir: d.join("state"),
            channel: "stable".into(),
            old_cys,
            rpc: Box::new(move |_, _| if up.exists() { Ok(json!({"daemon_pid": 1})) } else { Err("데몬 없음".into()) }),
            settle_secs: 0,
            dry_run: false,
            counsel_dir: Some(d.join("counsel")),
        };
        let a: crate::update::feed::Asset = serde_json::from_value(json!({"url": "", "size": 0, "sha256": "", "max_unpacked": 0, "target": "x", "release_seq": 9})).unwrap();
        let cand = Candidate { asset: a, version: "1.1.9".into(), release_seq: 9, installed_revoked: false, notes_ko: None, feed_rev: None,
            envelope_sha256: None, envelope_signed_at: None, release_b64: None, release_sig_b64: None };
        (d, upd, root, RealOps::new(env, "fedcba9876543210fedcba9876543210:2".into(), cand, "1.1.8".into()))
    }

    #[cfg(unix)]
    pub(crate) fn calls(d: &Path) -> Vec<String> {
        std::fs::read_to_string(d.join("calls.log")).unwrap_or_default().lines().map(str::to_string).collect()
    }

    /// `settled_seats`: org.status 를 순서대로 답하는 시험 대역 · 마지막 답을 되풀이.
    #[cfg(unix)]
    fn seat_ops(rc: Option<i32>, sessions: &'static [&'static str]) -> (RealOps, Baseline, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (d, _upd, _root, mut ops) = recon_rig("seats");
        let _ = std::fs::remove_dir_all(&d);
        let n = std::sync::Arc::new(AtomicUsize::new(0));
        let seen = n.clone();
        let org = |sess: &str| json!({"surfaces": [{"role": "worker-a", "agent": "claude", "registered_session_id": sess}]});
        ops.env.rpc = Box::new(move |m, _| {
            assert_eq!(m, "org.status");
            let i = seen.fetch_add(1, Ordering::SeqCst);
            Ok(org(sessions[i.min(sessions.len() - 1)]))
        });
        ops.last_rotate_rc = rc;
        let b0 = Baseline { seats: seats_from_org(&org("s1")), ..Default::default() };
        (ops, b0, n)
    }

    #[cfg(unix)]
    #[test]
    fn settled_seats_waits_for_session_then_stops() {
        use std::sync::atomic::Ordering;
        let (mut ops, b0, n) = seat_ops(Some(0), &["", "", "s1"]);
        assert_eq!(ops.settled_seats(&b0).unwrap(), b0.seats, "등록이 늦어도 같은 세션을 읽어 낸다");
        assert_eq!(n.load(Ordering::SeqCst), 3);
        assert!(ops.session_unverified.is_empty());

        let (mut ops, b0, n) = seat_ops(Some(0), &["", "s2"]);
        let seats = ops.settled_seats(&b0).unwrap();
        assert_eq!(verify::seat_match(&b0.seats, &seats), verify::SeatMatch::Differ, "채워졌는데 다름 = 기다림 끝 · 판정은 실패");
        assert_eq!(n.load(Ordering::SeqCst), 2);
        assert!(ops.session_unverified.is_empty());

        let (mut ops, b0, n) = seat_ops(Some(25), &[""]);
        ops.settled_seats(&b0).unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 1, "rc 25 는 세션을 대조하지 않는다");

        let (mut ops, b0, n) = seat_ops(Some(0), &[""]);
        let t = std::time::Instant::now();
        let seats = ops.settled_seats(&b0).unwrap();
        assert!(t.elapsed() >= SESSION_WAIT, "상한까지 기다린다");
        assert!(n.load(Ordering::SeqCst) > 2, "간격 짧게 다시 읽는다");
        assert_eq!(ops.session_unverified, vec!["worker-a".to_string()], "상한 초과 = 기록");
        assert_eq!(verify::seat_match(&b0.seats, &seats), verify::SeatMatch::SessionPending(vec!["worker-a".into()]));
        let again = seat_ops(Some(0), &["s1"]).1;
        ops.env.rpc = Box::new(|_, _| Ok(json!({"surfaces": [{"role": "worker-a", "agent": "claude", "registered_session_id": "s1"}]})));
        ops.settled_seats(&again).unwrap();
        assert!(ops.session_unverified.is_empty(), "다음 V3 가 세션을 확인하면 기록을 비운다");
    }

    /// 저널 두 슬롯을 못 읽게(전체 손상).
    pub(crate) fn corrupt_journal(upd: &Path) {
        for f in [super::super::journal::JOURNAL_FILE, super::super::journal::JOURNAL_PREV_FILE] {
            std::fs::write(upd.join(f), b"{torn").unwrap();
        }
    }

    /// ★4판(codex 3R N3′ · Fable 3R M5) 종단: 실 러너가 S1→S8(실 스냅샷)→S9 기록 뒤 죽음 → 팩·사용자 파일 어긋남 → 저널 전체 손상 →
    /// **`Runner::recover`**(실 RealOps) → 이번 시도 판정 → 대조 → 데몬 정지(`rotate --stop-only`) → 복원 → 종결 저널 → **재기동**
    /// (`rotate --skip-drain`) · 시도 기록 삭제 · 앱 알림 장부 무접촉. 정식 자리 판정만 시험 주입(맥 codesign 실물 = C13 시험).
    #[cfg(unix)]
    #[test]
    fn corrupt_journal_recover_reconstructs_from_this_attempt_and_restarts_daemon() {
        use super::super::runner::{tests::Sim, Fault, Outcome, Runner, ATTEMPT_FILE};
        // ★후속 2판: 새 판 판정은 S9 행으로 간다(러너 시험 new_reconstruct_routes_through_s9_row_… · 아래 reconstruct_new_…) — 여기는 옛 판
        for (judge_old, tag) in [(true, "recon-old")] {
            let (d, upd, root, mut ops) = recon_rig(tag);
            ops.judge_is_old = Some(judge_old);
            let mut sim = Sim::new(Os::Mac);
            sim.real_snapshot = Some((root.clone(), super::super::snapshot::backup_root(&upd).join("8-tnow")));
            let mut r = Runner::new(&upd, "0123456789abcdef0123456789abcdef", 1, &mut sim);
            r.fault = Fault::parse("kill@S9_SWAPPED:after");
            r.soft_kill = true;
            assert!(matches!(r.run(), Outcome::Killed(..)), "{tag}");
            // 교체 도중: 팩 본문·지침·사용자 파일이 바뀜 + 앱 장부 갱신
            std::fs::write(root.join("pack/lib/x.py"), "v2-new").unwrap();
            std::fs::write(root.join("pack/MASTER_DIRECTIVE.md"), "D2").unwrap();
            std::fs::write(root.join("local/me.md"), "clobbered").unwrap();
            std::fs::write(root.join("update/app-notify.json"), "N1").unwrap();
            std::fs::remove_file(d.join("daemon.up")).unwrap(); // S7 에서 내린 본부 데몬
            corrupt_journal(&upd);
            let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops);
            rec.soft_kill = true;
            assert_eq!(rec.recover(), Outcome::Nothing, "{tag}");
            let c = calls(&d);
            assert_eq!(c.len(), 2, "{tag}: 정지 1 + 재기동 1 {c:?}");
            assert!(c[0].contains("--stop-only") && !c[1].contains("--stop-only") && c[1].starts_with("rotate --skip-drain --txn"), "{tag}: {c:?}");
            assert_eq!(std::fs::read_to_string(root.join("local/me.md")).unwrap(), "mine", "{tag}: 사용자 파일 = 이번 시도 스냅샷");
            assert_eq!(std::fs::read_to_string(root.join("pack/MASTER_DIRECTIVE.md")).unwrap(), "D1", "{tag}: 사용자 지침 = V5 대조");
            let want_pack = if judge_old { "v1" } else { "v2-new" };
            assert_eq!(std::fs::read_to_string(root.join("pack/lib/x.py")).unwrap(), want_pack, "{tag}: 팩 본문(옛 = 복원 · 새 = 무접촉)");
            assert_eq!(std::fs::read_to_string(root.join("update/app-notify.json")).unwrap(), "N1", "{tag}: app-notify 무접촉");
            assert!(super::super::journal::read(&upd).journal().map(|j| j.state.is_terminal()).unwrap_or(false), "{tag}: 종결 저널");
            assert!(!upd.join(ATTEMPT_FILE).exists(), "{tag}: 시도 기록 삭제");
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// S9 기록 뒤 죽은 실 러너(S8 = 실 스냅샷) — 재구성 시험 공통 앞단.
    #[cfg(unix)]
    fn killed_after_swap(upd: &Path, root: &Path) {
        use super::super::runner::{tests::Sim, Fault, Outcome, Runner};
        let mut sim = Sim::new(Os::Mac);
        sim.real_snapshot = Some((root.to_path_buf(), super::super::snapshot::backup_root(upd).join("8-tnow")));
        let mut r = Runner::new(upd, "0123456789abcdef0123456789abcdef", 1, &mut sim);
        r.fault = Fault::parse("kill@S9_SWAPPED:after");
        r.soft_kill = true;
        assert!(matches!(r.run(), Outcome::Killed(..)));
    }

    /// ★5판(codex 4R BLOCK N3″) 종단: 이번 시도 기록이 ⓐ 없음 ⓑ 손상 ⓒ 남은 저널 슬롯 txn 과 불일치 — 셋 다 **재구성 불가**: 실
    /// `Runner::recover`(실 RealOps) → 실행층 호출 0(정지·복원·재기동 0) · 손상 저널 그대로 = 부팅 가드 유지 · seats_blocked 기록 ·
    /// 사용자 트리 무접촉(훼손 그대로 = 사람 몫). 뮤턴트 U2-ATTEMPTOPEN(4판 fail-open 재현) = ⓐ 적색.
    #[cfg(unix)]
    #[test]
    fn reconstruct_fails_closed_when_this_attempt_is_missing_corrupt_or_foreign() {
        use super::super::runner::{attempt_begin, boot_guard, Outcome, Runner, ATTEMPT_FILE};
        for case in ["missing", "corrupt", "foreign"] {
            let (d, upd, root, mut ops) = recon_rig(&format!("recon-fc-{case}"));
            ops.judge_is_old = Some(true);
            killed_after_swap(&upd, &root);
            std::fs::write(root.join("local/me.md"), "clobbered").unwrap();
            std::fs::remove_file(d.join("daemon.up")).unwrap();
            match case {
                "missing" => {
                    std::fs::remove_file(upd.join(ATTEMPT_FILE)).unwrap();
                    corrupt_journal(&upd);
                }
                "corrupt" => {
                    std::fs::write(upd.join(ATTEMPT_FILE), b"{torn").unwrap();
                    corrupt_journal(&upd);
                }
                _ => {
                    // 한 슬롯만 손상(Degraded) — 남은 슬롯 txn(0123…) 이 기록 계보 밖
                    attempt_begin(&upd, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
                    std::fs::write(upd.join(super::super::journal::JOURNAL_FILE), b"{torn").unwrap();
                    assert!(matches!(super::super::journal::read(&upd), super::super::journal::ReadOutcome::Degraded(..)), "{case}");
                }
            }
            let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops);
            rec.soft_kill = true;
            let o = rec.recover();
            assert!(matches!(&o, Outcome::SeatsBlocked(f) if f.detail.contains("이번 시도 기록")), "{case}: {o:?}");
            assert!(boot_guard(&upd).map(|g| g.starts_with("journal_")).unwrap_or(false), "{case}: 부팅 가드 유지");
            assert!(calls(&d).is_empty(), "{case}: 정지·재기동 0 {:?}", calls(&d));
            assert_eq!(std::fs::read_to_string(root.join("local/me.md")).unwrap(), "clobbered", "{case}: 대조 원천 없음 = 복원 0");
            let st = std::fs::read_to_string(upd.join("state.json")).unwrap_or_default();
            assert!(st.contains("seats_blocked"), "{case}: seats_blocked 표지 {st}");
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// ★5판(codex 4R M5) 종단: 재기동 판정 = 데몬 생존 실측 · 종결은 재기동 확인 뒤. ⓐ 트리 일치 + S7 에서 이미 내린 데몬 → 정지 0 ·
    /// 재기동 1 · 종결 ⓑ 재기동 실패 → seats_blocked · 저널 = 비종결 S7(부팅 가드 유지) · 다음 복구기 = S7 행(옛 바이너리 기동 뒤 보류)
    /// ⓒ 트리 일치 + 데몬 살아 있음 → 호출 0 · 종결. 뮤턴트 U2-RESTART = ⓐ 적색.
    #[cfg(unix)]
    #[test]
    fn reconstruct_restarts_by_daemon_liveness_and_keeps_guard_until_restarted() {
        use super::super::journal::{read, State};
        use super::super::runner::{boot_guard, Outcome, Runner};
        for case in ["stopped", "restart-fails", "alive"] {
            let (d, upd, root, mut ops) = recon_rig(&format!("recon-m5-{case}"));
            ops.judge_is_old = Some(true);
            killed_after_swap(&upd, &root);
            if case != "alive" {
                std::fs::remove_file(d.join("daemon.up")).unwrap();
            }
            if case == "restart-fails" {
                std::fs::write(d.join("restart.fail"), "1").unwrap();
            }
            corrupt_journal(&upd);
            let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops);
            rec.soft_kill = true;
            let o = rec.recover();
            let c = calls(&d);
            assert!(c.iter().all(|l| !l.contains("--stop-only")), "{case}: 트리 일치 = 정지 0 {c:?}");
            match case {
                "stopped" => {
                    assert_eq!(o, Outcome::Nothing, "{case}");
                    assert_eq!(c.len(), 1, "{case}: 재기동 1 {c:?}");
                    assert!(boot_guard(&upd).is_none() && read(&upd).journal().unwrap().state.is_terminal(), "{case}: 종결");
                }
                "restart-fails" => {
                    assert!(matches!(o, Outcome::SeatsBlocked(_)), "{case}: {o:?}");
                    assert_eq!(read(&upd).journal().unwrap().state, State::Stopped, "{case}: 비종결 S7");
                    assert!(boot_guard(&upd).unwrap().starts_with("recover_pending"), "{case}: 부팅 가드 유지");
                    assert!(std::fs::read_to_string(upd.join("state.json")).unwrap_or_default().contains("seats_blocked"));
                    // 다음 복구기: S7 행 = 옛(정식 자리) 바이너리 기동 뒤 보류
                    std::fs::remove_file(d.join("restart.fail")).unwrap();
                    let mut rec = Runner::new(&upd, "abababababababababababababababab", 3, &mut ops);
                    rec.soft_kill = true;
                    assert!(matches!(rec.recover(), Outcome::Deferred(_)));
                    assert!(boot_guard(&upd).is_none() && d.join("daemon.up").exists(), "{case}: 재시도 = 기동·종결");
                }
                _ => {
                    assert_eq!(o, Outcome::Nothing, "{case}");
                    assert!(c.is_empty(), "{case}: 호출 0 {c:?}");
                    assert!(boot_guard(&upd).is_none(), "{case}");
                }
            }
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// ★후속(Fable 5R n10) 종단: 재구성 → 재기동 실패(S7 유지 · 저널 토큰 = 복구기 fedcba…) → **한 슬롯이 더 손상**(Degraded · 남은 슬롯
    /// txn = fedcba…) → 다음 복구기가 같은 시도로 다시 재구성(계보 = 0123… + fedcba…) → 재기동 · 종결. 계보를 잇지 않으면(뮤턴트
    /// U2-LINEAGE) 남은 슬롯 txn 이 계보 밖 = Mismatch = seats_blocked(스냅샷이 멀쩡한데 자동 회복 포기).
    #[cfg(unix)]
    #[test]
    fn reconstruct_lineage_survives_restart_failure_then_one_more_torn_slot() {
        use super::super::journal::{read, ReadOutcome, State, JOURNAL_FILE};
        use super::super::runner::{boot_guard, Outcome, Runner, ATTEMPT_FILE};
        let (d, upd, root, mut ops) = recon_rig("recon-n10");
        ops.judge_is_old = Some(true);
        killed_after_swap(&upd, &root);
        std::fs::remove_file(d.join("daemon.up")).unwrap();
        std::fs::write(d.join("restart.fail"), "1").unwrap();
        corrupt_journal(&upd);
        let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops);
        rec.soft_kill = true;
        assert!(matches!(rec.recover(), Outcome::SeatsBlocked(_)));
        assert_eq!(read(&upd).journal().unwrap().state, State::Stopped, "재기동 실패 = 비종결 S7");
        // 한 슬롯 더 손상 — 남은 슬롯 = 재구성이 쓴 Locked(fedcba…)
        std::fs::write(upd.join(JOURNAL_FILE), b"{torn").unwrap();
        assert!(matches!(read(&upd), ReadOutcome::Degraded(ref j, _) if j.txn_id == "fedcba9876543210fedcba9876543210"));
        std::fs::remove_file(d.join("restart.fail")).unwrap();
        let mut rec = Runner::new(&upd, "abababababababababababababababab", 3, &mut ops);
        rec.soft_kill = true;
        let o = rec.recover();
        assert_eq!(o, Outcome::Nothing, "같은 시도로 재구성 · 재기동 · 종결: {o:?}");
        assert!(boot_guard(&upd).is_none() && read(&upd).journal().unwrap().state.is_terminal(), "종결");
        assert!(d.join("daemon.up").exists(), "재기동");
        assert!(!upd.join(ATTEMPT_FILE).exists(), "시도 기록 삭제");
        assert_eq!(std::fs::read_to_string(root.join("local/me.md")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★후속 2판(codex 1R #1·#6 · agy 1R #4): stage 자리의 열쇠 = **저널 `origin_txn`**(S1 txn · 인수 뒤에도 그대로) — ⓐ 인수 뒤(저널 txn =
    /// 새 토큰) 윈 S11 보존 = `stage/<원점>` 의 설치기를 복사 → `installers/9` 재검증(옛 stage 재사용 = 복사본의 설치기 sha256·A2 서명 재검증)
    /// ⓑ 시도 기록에 `../..` 을 심어도 경로 재료가 아니다 — release() 뒤 `update/` 밖 희생 폴더 그대로 ⓒ 원점 없음(형식 밖·빈 값) = stage 자리
    /// 없음 → 보존 실패(사유)·삭제 0(복구기 토큰을 원점으로 가장 0) ⓓ `stage/<원점>` 이 밖을 가리키는 심볼릭 링크 = 삭제 0.
    /// 뮤턴트 U2-STAGETXN(열쇠 = 지금 저널 txn = 1판 이전) = ⓐ 적.
    #[cfg(unix)]
    #[test]
    fn stage_is_the_journal_origin_never_the_attempt_or_recovery_token() {
        use super::super::runner::{attempt_begin, attempt_takeover, ATTEMPT_FILE};
        use crate::update::feed::fixture::{body_json, NOW};
        use crate::update::keys::testkit::Keys;
        let _l = super::super::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let k = Keys::new();
        let (d, upd, _root, mut ops) = recon_rig("stage-origin");
        std::fs::write(d.join("kr.json"), k.keyring_json()).unwrap();
        let _e = (
            crate::pack::EnvGuard::set("CYS_UPDATE_TEST_KEYRING", d.join("kr.json")),
            crate::pack::EnvGuard::set("CYS_UPDATE_NOW", NOW.to_string()),
        );
        let (t1, t2) = ("0123456789abcdef0123456789abcdef", "fedcba9876543210fedcba9876543210");
        let setup = b"MZ-setup".to_vec();
        let mut body = body_json(&k, 9);
        for a in body["assets"].as_object_mut().unwrap().values_mut() {
            a["sha256"] = json!(crate::update::feed::sha256_hex(&setup));
        }
        let bb = body.to_string().into_bytes();
        let e = base64::engine::general_purpose::STANDARD;
        use base64::Engine;
        ops.env.os = Os::Win;
        ops.cand.release_b64 = Some(e.encode(&bb));
        ops.cand.release_sig_b64 = Some(e.encode(k.u.sign(&bb)));
        let stage = upd.join("stage").join(t1);
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::write(stage.join(SETUP), &setup).unwrap();
        std::fs::write(stage.join(SETUP_SIG), k.a2.sign(&setup)).unwrap();
        // ⓐ 인수 뒤 저널(txn = t2 · 원점 = t1)
        let mut j = super::super::journal::Journal::new(t1, 1);
        j.txn_id = t2.into();
        j.release_seq = 9;
        let r = ops.preserve_release(&j);
        assert!(r.is_ok(), "ⓐ 인수 뒤 S11 보존 = 원점 stage 의 설치기: {r:?}");
        assert!(verify_installer_dir(&upd.join("installers/9"), 9, true).is_ok());
        assert_eq!(ops.stage_dir(&j), Some(stage.clone()));
        // ⓑ 시도 기록에 경로 탈출 값
        let victim = d.join("victim");
        std::fs::create_dir_all(victim.join("keep")).unwrap();
        attempt_begin(&upd, t1).unwrap();
        attempt_takeover(&upd, t1, t2).unwrap();
        std::fs::write(upd.join(ATTEMPT_FILE), json!({"txn_id": "../../victim", "lineage": [t2]}).to_string()).unwrap();
        let mut stray = super::super::journal::Journal::new("../../victim", 1);
        stray.txn_id = t2.into();
        ops.release(&j);
        ops.release(&stray);
        assert!(victim.join("keep").exists(), "ⓑ 경로 탈출 값 = 삭제 0");
        assert!(!stage.exists(), "검증된 원점 stage 는 정리");
        // ⓒ 원점 없음 = 가장 0
        let mut lost = super::super::journal::Journal::new(t2, 2);
        lost.origin_txn = String::new();
        lost.release_seq = 9;
        let _ = std::fs::remove_dir_all(upd.join("installers/9"));
        assert_eq!(ops.stage_dir(&lost), None, "ⓒ 원점 없음 = stage 자리 없음");
        assert!(ops.preserve_release(&lost).unwrap_err().detail.contains("원점"), "ⓒ 보존 실패 사유");
        // ⓓ 원점 stage 가 밖을 가리키는 링크
        std::fs::create_dir_all(upd.join("stage")).unwrap();
        std::os::unix::fs::symlink(&victim, upd.join("stage").join(t1)).unwrap();
        ops.release(&j);
        assert!(victim.join("keep").exists(), "ⓓ 밖을 가리키는 링크 = 삭제 0");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★후속 2판(agy 1R #1 실측 재현): 「복구기의 후보는 늘 비어 있다」 → 반은 아니다 — 후보는 러너가 S2 전에 남긴 `candidate.json` 에서
    /// 복원되고(S11 재료 feed_rev·봉투·signed_at·서명 본문 그대로) · 파일이 없을 때만 빈 후보다. 빈 후보면 **새 판 판정 자체가 불가**(윈 실
    /// 판정 = 후보 페이로드 매니페스트 대조 · 빈 후보 = 대조 재료 없음 → 재구성 불가) · 후보가 있어도 시도 저널 사본의 판이 후보와 다르면
    /// 재구성 불가(다른 실행의 후보·시도 섞임 차단). 1판 시험이 못 잡은 이유 = 후보 칸을 시험이 손으로 채우고 판정을 주입(judge_is_old)해
    /// 복원 입구(`recovery_candidate`)와 판정의 후보 묶음을 둘 다 우회했다.
    #[cfg(unix)]
    #[test]
    fn reconstruct_new_needs_restored_candidate_of_the_same_release() {
        use super::super::runner::{attempt_begin, attempt_note_journal, current_attempt, AttemptView};
        use crate::update::feed::fixture::{body_json, NOW};
        use crate::update::keys::testkit::Keys;
        let _l = super::super::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (d, upd, _root, mut ops) = recon_rig("recon-cand");
        let k = Keys::new();
        std::fs::write(d.join("kr.json"), k.keyring_json()).unwrap();
        let _e = (
            crate::pack::EnvGuard::set("CYS_UPDATE_TEST_KEYRING", d.join("kr.json")),
            crate::pack::EnvGuard::set("CYS_UPDATE_NOW", NOW.to_string()),
        );
        // 복원 입구: 서명 본문을 다시 검증하고 그 본문 행으로 자산을 **다시 만든다**(★후속 3판 Opus 2R M1) · S11 재료 그대로
        let bb = body_json(&k, 9).to_string().into_bytes();
        let e = base64::engine::general_purpose::STANDARD;
        use base64::Engine;
        ops.cand.feed_rev = Some(7);
        ops.cand.envelope_sha256 = Some("ab".repeat(32));
        ops.cand.envelope_signed_at = Some(1);
        ops.cand.release_b64 = Some(e.encode(&bb));
        ops.cand.release_sig_b64 = Some(e.encode(k.u.sign(&bb)));
        let mut forged = ops.cand.clone();
        forged.asset.sha256 = "ee".repeat(32); // 파일의 자산 칸 변조 — 무시돼야 한다
        super::super::quiesce::write_json(&upd, CANDIDATE_FILE, &forged).unwrap();
        let got = super::super::auto::recovery_candidate(&upd).unwrap();
        assert_eq!((got.feed_rev, got.release_seq, got.release_b64.as_deref()), (Some(7), 9, ops.cand.release_b64.as_deref()), "S11 재료째 복원");
        assert!(got.asset.sha256 != forged.asset.sha256 && got.asset.target == crate::update::buildinfo::TARGET, "자산 = 서명 본문 행(파일 칸 무시)");
        let mut bad = ops.cand.clone();
        bad.release_sig_b64 = Some(e.encode(k.f.sign(&bb)));
        super::super::quiesce::write_json(&upd, CANDIDATE_FILE, &bad).unwrap();
        assert_eq!(super::super::auto::recovery_candidate(&upd).unwrap().release_seq, 0, "본문 서명 실패 = 빈 후보");
        ops.cand = got;
        std::fs::remove_file(upd.join(CANDIDATE_FILE)).unwrap();
        let empty = super::super::auto::recovery_candidate(&upd).unwrap();
        assert!(empty.feed_rev.is_none() && empty.release_seq == 0, "파일 없음 = 빈 후보");
        // 시도(S9 사본 = 판 8 · 후보 = 9) — 실 판정 대신 주입한 「새 판」 이어도 판이 다르면 재구성 불가
        let t1 = "0123456789abcdef0123456789abcdef";
        attempt_begin(&upd, t1).unwrap();
        let mut copy = super::super::journal::Journal::new(t1, 1);
        copy.state = super::super::journal::State::Swapped;
        copy.release_seq = 8;
        copy.snapshot_dir = upd.join("backup/8-x").to_string_lossy().to_string();
        let _ = &d;
        attempt_note_journal(&upd, &copy).unwrap();
        let a = match current_attempt(&upd, &super::super::journal::ReadOutcome::Absent) {
            AttemptView::Ok(a) => a,
            v => panic!("{v:?}"),
        };
        ops.judge_is_old = Some(false);
        let e = ops.reconstruct(&a).unwrap_err();
        assert!(e.detail.contains("≠ 후보"), "판 불일치 = 재구성 불가: {}", e.detail);
        // 빈 후보 + 실 윈 판정 = 새 판 판정 불가(대조 재료 없음)
        ops.cand = empty;
        ops.env.os = Os::Win;
        ops.judge_is_old = None;
        assert!(ops.reconstruct(&a).is_err() && !ops.reconstructed_new(), "빈 후보 = 새 판 판정 0");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★후속 3판(Opus 2R m1): 새 판 재구성 **성공 경로를 실 RealOps 로** — 실 러너가 S9 기록 뒤 죽음(실 스냅샷 · 시도 기록 저널 사본) → 두 슬롯
    /// 손상 → 실 `Runner::recover`(실 RealOps · candidate 는 서명 본문 · 시험 키링) → 재구성(사본 검사) → S9 재기록 → 정식 자리 판정(주입 = 새 판) →
    /// S10 실 `rotate`(가짜 cys 가 데몬 표지 생성) → V1~V9(주입 = 통과) → **실 S11**(installers/9 보존·재검증 + 수용 기록) → DONE · 결과 =
    /// last_result `ok` 하나 · 시도 기록 삭제. 주입은 맥 codesign 실물·좌석·doctor 가 필요한 두 판정뿐.
    #[cfg(unix)]
    #[test]
    fn new_reconstruct_success_path_through_real_ops_reaches_done_with_s11() {
        use super::super::runner::{Outcome, Runner, ATTEMPT_FILE};
        use crate::update::feed::fixture::{body_json, NOW};
        use crate::update::keys::testkit::Keys;
        let _l = super::super::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let k = Keys::new();
        let (d, upd, root, mut ops) = recon_rig("recon-real-ok");
        std::fs::write(d.join("kr.json"), k.keyring_json()).unwrap();
        let _e = (
            crate::pack::EnvGuard::set("CYS_UPDATE_TEST_KEYRING", d.join("kr.json")),
            crate::pack::EnvGuard::set("CYS_UPDATE_NOW", NOW.to_string()),
        );
        let bb = body_json(&k, 9).to_string().into_bytes();
        let e = base64::engine::general_purpose::STANDARD;
        use base64::Engine;
        let mut c = ops.cand.clone();
        c.release_seq = 9;
        c.feed_rev = Some(7);
        c.envelope_sha256 = Some("ab".repeat(32));
        c.envelope_signed_at = Some(NOW - 50);
        c.release_b64 = Some(e.encode(&bb));
        c.release_sig_b64 = Some(e.encode(k.u.sign(&bb)));
        super::super::quiesce::write_json(&upd, CANDIDATE_FILE, &c).unwrap();
        ops.cand = super::super::auto::recovery_candidate(&upd).unwrap(); // 복구기 입구와 같은 복원(서명 본문 재검증)
        assert_eq!(ops.cand.release_seq, 9);
        killed_after_swap(&upd, &root);
        std::fs::remove_file(d.join("daemon.up")).unwrap();
        corrupt_journal(&upd);
        ops.judge_is_old = Some(false);
        ops.canon_override = Some(Canon::New);
        ops.verify_ok = true;
        let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops);
        rec.soft_kill = true;
        let o = rec.recover();
        assert_eq!(o, Outcome::Done, "{o:?}");
        assert_eq!(super::super::journal::read(&upd).journal().unwrap().state, super::super::journal::State::Done);
        assert!(d.join("daemon.up").exists() && calls(&d).iter().any(|l| l.starts_with("rotate --skip-drain")), "S10 실 rotate: {:?}", calls(&d));
        assert!(verify_installer_dir(&upd.join("installers/9"), 9, false).is_ok(), "S11 = installers/9 보존·재검증");
        let acc: Value = serde_json::from_slice(&std::fs::read(super::super::check::accepted_path(&upd, "cysr", "stable")).unwrap()).unwrap();
        assert_eq!(acc["installed_release_seq"], json!(9), "S11 수용 기록");
        let st: Value = serde_json::from_slice(&std::fs::read(upd.join("state.json")).unwrap()).unwrap();
        assert_eq!(st["last_result"]["kind"], json!("ok"), "결과 = ok {st}");
        assert!(!upd.join(ATTEMPT_FILE).exists(), "성공 뒤 시도 기록 삭제");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★후속 3판(Opus 2R m6): ⑫ 배선 = 윈 **S2**(데몬 정지 호출 전 · 후보 내려받기 전)에서 설치판 롤백 자산을 받는다 — 보관소에 없으면
    /// S2 가 `update.no_rollback_asset` 로 멈춘다(후보 내려받기·rotate 호출 0). 뮤턴트 U2-S2FILL(S2 호출 끔) = 후보 내려받기 단계 오류 = 적.
    #[cfg(unix)]
    #[test]
    fn win_s2_fetches_rollback_assets_before_candidate_download_and_daemon_stop() {
        let _l = super::super::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (d, _upd, _root, mut ops) = recon_rig("s2-fill");
        std::fs::create_dir_all(d.join("arch")).unwrap();
        let _e = crate::pack::EnvGuard::set(super::super::net::ENV_FEED_URL, format!("file://{}", d.join("arch").display()));
        ops.env.os = Os::Win;
        ops.cand.asset.url = "https://github.com/oogisoogi/cys-ro/releases/download/v1.1.9/cysr_x64-setup.exe".into();
        let mut j = super::super::journal::Journal::new("0123456789abcdef0123456789abcdef", 1);
        let f = ops.fetch(&mut j).unwrap_err();
        assert!(f.code == ErrCode::NoRollbackAsset && f.step == "S2", "S2 = 롤백 자산 먼저: {f:?}");
        assert!(calls(&d).is_empty(), "rotate·자식 호출 0: {:?}", calls(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★후속 3판(Opus 2R m7): 윈 롤백(RB_SWAPPED)에서 설치판 자산이 S8 뒤 사라졌으면 보관소에서 1회 다시 받아 재검증을 지난다(그 뒤 옛
    /// 설치기 실행 — 이 맥 시험에선 실행 단계의 다른 실패만 남는다) · 뮤턴트 U2-RBFILL(재받기 0 = 2판) = `update.no_rollback_asset` = 적.
    #[cfg(unix)]
    #[test]
    fn win_rollback_refills_missing_rollback_assets_from_archive() {
        use crate::update::feed::fixture::NOW;
        use crate::update::keys::testkit::Keys;
        let _l = super::super::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let k = Keys::new();
        let (bb, sig, setup, a2, url, sig_url) = archive_fixture(&k);
        let (d, upd, _root, mut ops) = recon_rig("rb-refill");
        let arch = d.join("arch");
        std::fs::create_dir_all(arch.join("cysr/releases")).unwrap();
        std::fs::write(arch.join("cysr/releases/8.json"), &bb).unwrap();
        std::fs::write(arch.join("cysr/releases/8.json.minisig"), &sig).unwrap();
        std::fs::write(d.join("kr.json"), k.keyring_json()).unwrap();
        let _e = (
            crate::pack::EnvGuard::set("CYS_UPDATE_TEST_KEYRING", d.join("kr.json")),
            crate::pack::EnvGuard::set("CYS_UPDATE_NOW", NOW.to_string()),
            crate::pack::EnvGuard::set(super::super::net::ENV_FEED_URL, format!("file://{}", arch.display())),
        );
        ops.env.os = Os::Win;
        let (s2, a22) = (setup.clone(), a2.clone());
        ops.asset_get = Some(Box::new(move |u: &str, _m: u64| if u == url { Ok(s2.clone()) } else if u == sig_url { Ok(a22.clone()) } else { Err(format!("없음 {u}")) }));
        let mut j = super::super::journal::Journal::new("0123456789abcdef0123456789abcdef", 1);
        j.from_release_seq = 8;
        j.prev_installer = Some(PrevInstaller { path: upd.join("installers/8").join(SETUP).to_string_lossy().to_string(), sha256: crate::update::feed::sha256_hex(&setup), release_seq: 8 });
        let r = ops.rb_swap(&j);
        assert!(verify_installer_dir(&upd.join("installers/8"), 8, true).is_ok(), "롤백 중 보관소에서 다시 채움: {r:?}");
        assert!(!matches!(&r, Err(f) if f.code == ErrCode::NoRollbackAsset), "롤백 자산 판정 통과: {r:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★후속 3판(Opus 2R M1 · agy 1R a4 잔여): 윈 S9b 재실행 전 stage 설치기 재검증 — 페이로드 불일치로 재실행 갈래에 들어가도 ⓐ 설치기
    /// 바이트 변조 ⓑ A2 서명 아닌 키 ⓒ stage_path 가 원점 stage 밖 = `update.win_a2_sig_bad`(S9b) · 설치기 실행 0. 뮤턴트 U2-STAGESIG = 적.
    #[cfg(unix)]
    #[test]
    fn win_s9b_rerun_reverifies_stage_installer_before_running_it() {
        use crate::update::feed::fixture::NOW;
        use crate::update::keys::testkit::Keys;
        let _l = super::super::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let k = Keys::new();
        let t1 = "0123456789abcdef0123456789abcdef";
        for case in ["tamper", "badsig", "elsewhere"] {
            let (d, upd, _root, mut ops) = recon_rig(&format!("s9b-{case}"));
            std::fs::write(d.join("kr.json"), k.keyring_json()).unwrap();
            let _e = (
                crate::pack::EnvGuard::set("CYS_UPDATE_TEST_KEYRING", d.join("kr.json")),
                crate::pack::EnvGuard::set("CYS_UPDATE_NOW", NOW.to_string()),
            );
            ops.env.os = Os::Win;
            let setup = b"MZ-setup-9".to_vec();
            ops.cand.asset.sha256 = crate::update::feed::sha256_hex(&setup);
            ops.cand.asset.size = setup.len() as u64;
            ops.cand.asset.payload_manifest = Some(vec![crate::update::feed::PayloadEntry { path: "cys.exe".into(), size: 1, sha256: "aa".repeat(32) }]);
            let stage = upd.join("stage").join(t1);
            std::fs::create_dir_all(&stage).unwrap();
            std::fs::write(stage.join(SETUP), if case == "tamper" { b"MZ-evil-9!".to_vec() } else { setup.clone() }).unwrap();
            std::fs::write(stage.join(SETUP_SIG), if case == "badsig" { k.u.sign(&setup) } else { k.a2.sign(&setup) }).unwrap();
            let mut j = super::super::journal::Journal::new(t1, 1);
            j.stage_path = if case == "elsewhere" { d.join("x/setup.exe") } else { stage.join(SETUP) }.to_string_lossy().to_string();
            j.stage_tree_sha256 = ops.cand.asset.sha256.clone();
            j.from_release_seq = 8;
            let f = ops.payload_ok(&j).unwrap_err();
            assert!(f.code == ErrCode::WinA2SigBad && f.step == "S9b", "{case}: 설치기 실행 전 거부 {f:?}");
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// ★후속 2판(codex 1R #8 · agy 1R #6): post_verify 의 기준선 원천 = 이 저널 계보의 **종결 안 된** 시도 기록뿐 — 종결 표지(`ended`) 기록·
    /// 남의 계보 = V0(기준선 없음). 살아 있는 기록 = V0 통과(그 뒤 V 들은 시험 틀에서 실패해도 V0 는 아님). 뮤턴트 U2-PVATTEMPT(원시 읽기) = 적.
    #[cfg(unix)]
    #[test]
    fn post_verify_baseline_only_from_live_attempt_of_this_lineage() {
        use super::super::runner::{attempt_begin, attempt_set_baseline, ATTEMPT_FILE};
        let (d, upd, root, mut ops) = recon_rig("pv-attempt");
        let t1 = "0123456789abcdef0123456789abcdef";
        attempt_begin(&upd, t1).unwrap();
        let b0 = Baseline { user: verify::collect_user_tree(&root).unwrap(), ..Default::default() };
        attempt_set_baseline(&upd, t1, json!(b0)).unwrap();
        let j = super::super::journal::Journal::new(t1, 1);
        let live = ops.post_verify(&j, false).unwrap_err();
        assert_ne!(live.step, "V0", "살아 있는 기록 = 기준선 있음: {live:?}");
        let mut a: Value = serde_json::from_slice(&std::fs::read(upd.join(ATTEMPT_FILE)).unwrap()).unwrap();
        a["ended"] = json!(true);
        std::fs::write(upd.join(ATTEMPT_FILE), a.to_string()).unwrap();
        let ended = ops.post_verify(&j, false).unwrap_err();
        assert_eq!(ended.step, "V0", "종결 표지 기록 = 원천 아님: {ended:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★후속 2판 ⑫ 시험 재료: 설치판 seq 8 의 U 서명 본문(모든 행 sha256 = 시험 설치기 · 이 기판 행에 a2_sig_url) + 받기 짝.
    #[cfg(unix)]
    fn archive_fixture(k: &crate::update::keys::testkit::Keys) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>, String, String) {
        use crate::update::feed::fixture::body_json;
        let setup = b"MZ-setup-8".to_vec();
        let mut body = body_json(k, 8);
        for a in body["assets"].as_object_mut().unwrap().values_mut() {
            a["sha256"] = json!(crate::update::feed::sha256_hex(&setup));
            a["size"] = json!(setup.len());
            a["a2_sig_url"] = json!("https://github.com/oogisoogi/cys-ro/releases/download/v1.1.8/cysr_x64-setup.exe.sig");
        }
        let row = body["assets"].as_object().unwrap().values().find(|a| a["target"] == json!(crate::update::buildinfo::TARGET)).unwrap().clone();
        let bb = body.to_string().into_bytes();
        let sig = k.u.sign(&bb);
        let a2 = k.a2.sign(&setup);
        (bb, sig, setup, a2, row["url"].as_str().unwrap().to_string(), row["a2_sig_url"].as_str().unwrap().to_string())
    }

    /// ★후속 2판 ⑫(설계 §3-7 ② · §6-1): 보관소에서 설치판 롤백 자산 받아 채우기 — ⓐ 없음 → 보관소 본문·서명 + 본문 행 url 의 설치기·A2
    /// 서명 → 재검증 통과 → `installers/8/` 접점 파일 4개 = Ok(true) ⓑ 다시 = 이미 있음 Ok(false)(받기 0) ⓒ 설치기 바꿔치기(sha256) · 본문
    /// 서명 아닌 키 · 보관소 미도달 = Err(사유) · 자리 무변경(임시 자리 남김 0).
    #[cfg(unix)]
    #[test]
    fn fill_installer_dir_from_archive_verifies_and_places_contract_files() {
        use crate::update::keys::testkit::Keys;
        let k = Keys::new();
        let kr = k.keyring();
        let (bb, sig, setup, a2, url, sig_url) = archive_fixture(&k);
        let d = std::env::temp_dir().join(format!("cys-u2-fill-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let feed = |b: Vec<u8>, s: Vec<u8>| move |rel: &str| match rel {
            "cysr/releases/8.json" => Ok(b.clone()),
            "cysr/releases/8.json.minisig" => Ok(s.clone()),
            r => Err(format!("없음 {r}")),
        };
        let gets = std::cell::Cell::new(0);
        let asset = |set: Vec<u8>| {
            let (url, sig_url, a2) = (url.clone(), sig_url.clone(), a2.clone());
            let gets = &gets;
            move |u: &str, _max: u64| {
                gets.set(gets.get() + 1);
                if u == url { Ok(set.clone()) } else if u == sig_url { Ok(a2.clone()) } else { Err(format!("없음 {u}")) }
            }
        };
        let r = fill_installer_dir(&d, 8, &kr, &feed(bb.clone(), sig.clone()), &asset(setup.clone()));
        assert_eq!(r, Ok(true), "ⓐ 받아 채움");
        let inst = d.join("installers/8");
        assert!(verify_installer_dir_with(&inst, 8, true, &bb, &sig, &kr).is_ok());
        for f in [REL_BODY, REL_SIG, SETUP, SETUP_SIG] {
            assert!(inst.join(f).is_file(), "접점 파일 {f}");
        }
        let n = gets.get();
        assert_eq!(fill_installer_dir(&d, 8, &kr, &feed(bb.clone(), sig.clone()), &asset(setup.clone())), Ok(false), "ⓑ 이미 있음");
        assert_eq!(gets.get(), n, "ⓑ 받기 0");
        std::fs::remove_dir_all(&inst).unwrap();
        let e1 = fill_installer_dir(&d, 8, &kr, &feed(bb.clone(), sig.clone()), &asset(b"MZ-evil-08".to_vec())).unwrap_err();
        let e2 = fill_installer_dir(&d, 8, &kr, &feed(bb.clone(), k.f.sign(&bb)), &asset(setup.clone())).unwrap_err();
        let e3 = fill_installer_dir(&d, 8, &kr, &|_r: &str| Err("미도달".to_string()), &asset(setup.clone())).unwrap_err();
        assert!(e1.contains("sha256") && e2.contains("body_rejected") && e3.contains("보관소 본문"), "ⓒ 사유: {e1} / {e2} / {e3}");
        assert!(!inst.exists() && !d.join("installers/.8.tmp").exists(), "ⓒ 자리 무변경");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★후속 2판 ⑫ 배선: 윈 S8 — `installers/<설치판>/` 이 없으면 실 RealOps 가 피드 뿌리(`CYS_UPDATE_FEED_URL` = file 보관소)의
    /// `cysr/releases/8.json` 에서 받아 채운 뒤 재검증하고 `prev_installer` 를 적는다 · 보관소에 없으면 `update.no_rollback_asset` + 보관소
    /// 사유(조용한 보류 0 · 일시 = 백오프). 뮤턴트 U2-FILL(받기 끔 = 2판 이전) = 적.
    #[cfg(unix)]
    #[test]
    fn win_s8_fills_missing_rollback_assets_from_archive_or_holds_with_reason() {
        use crate::update::feed::fixture::NOW;
        use crate::update::keys::testkit::Keys;
        let _l = super::super::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let k = Keys::new();
        let (bb, sig, setup, a2, url, sig_url) = archive_fixture(&k);
        for case in ["ok", "absent"] {
            let (d, upd, _root, mut ops) = recon_rig(&format!("fill-s8-{case}"));
            let arch = d.join("arch");
            std::fs::create_dir_all(arch.join("cysr/releases")).unwrap();
            if case == "ok" {
                std::fs::write(arch.join("cysr/releases/8.json"), &bb).unwrap();
                std::fs::write(arch.join("cysr/releases/8.json.minisig"), &sig).unwrap();
            }
            std::fs::write(d.join("kr.json"), k.keyring_json()).unwrap();
            let _e = (
                crate::pack::EnvGuard::set("CYS_UPDATE_TEST_KEYRING", d.join("kr.json")),
                crate::pack::EnvGuard::set("CYS_UPDATE_NOW", NOW.to_string()),
                crate::pack::EnvGuard::set(super::super::net::ENV_FEED_URL, format!("file://{}", arch.display())),
            );
            ops.env.os = Os::Win;
            let (s2, u2, a22, url2, sig_url2) = (setup.clone(), url.clone(), a2.clone(), url.clone(), sig_url.clone());
            let _ = u2;
            ops.asset_get = Some(Box::new(move |u: &str, _m: u64| if u == url2 { Ok(s2.clone()) } else if u == sig_url2 { Ok(a22.clone()) } else { Err(format!("없음 {u}")) }));
            let mut j = super::super::journal::Journal::new("0123456789abcdef0123456789abcdef", 1);
            j.from_release_seq = 8;
            j.release_seq = 9;
            let r = ops.snapshot(&mut j);
            match case {
                "ok" => {
                    assert!(r.is_ok(), "{r:?}");
                    assert!(verify_installer_dir(&upd.join("installers/8"), 8, true).is_ok(), "보관소에서 채움");
                    assert_eq!(j.prev_installer.as_ref().map(|p| p.release_seq), Some(8));
                }
                _ => {
                    let f = r.unwrap_err();
                    assert!(f.code == ErrCode::NoRollbackAsset && f.detail.contains("보관소"), "사유 있는 보류: {f:?}");
                }
            }
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// ★4판(Fable 3R M8 · n1·n2) 실 경로: 실 Runner::run_pack + 실 RealOps(pack_prepare 사본·pre-version · pack_apply 위임 자식 ·
    /// recover_pack) — 가짜 `cys` 는 dry-run 에 「반영 가능」, 적용에 커밋(.pack-version 1.1.0 + 지침 RefreshUser)만 흉내.
    /// ⓐ 적용 커밋 뒤 PACK_DONE 전 죽음 → 복구 = 전진 완료(지침 = 새 판 · 되돌림 0 · 혼합 팩 0) ⓑ PACK_APPLY 직후 죽음(미적용 · 사용자 파일
    /// 훼손) → 복구 = 사용자 트리 복원 ⓒ 성공 = PACK_DONE · 사본 정리(n2) · 결과 to_version = 팩 판(n1). 뮤턴트 U2-PACKCOMMIT = ⓐ 적색.
    #[cfg(unix)]
    #[test]
    fn pack_recovery_keeps_committed_pack_and_restores_only_uncommitted() {
        use super::super::runner::{Fault, Outcome, Runner};
        use std::os::unix::fs::PermissionsExt;
        let _l = crate::pack::PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for (case, spec) in [("commit", "kill@PACK_DONE:before"), ("partial", "kill@PACK_APPLY:after"), ("ok", "")] {
            let (d, upd, root, mut ops) = recon_rig(&format!("pack-{case}"));
            let _e = crate::pack::EnvGuard::set(crate::pack::ENV_PACK_DIR, root.join("pack"));
            std::fs::write(root.join("pack/.pack-version"), "1.0.0").unwrap();
            let script = format!(
                "#!/bin/sh\necho \"$@\" >> '{log}'\ncase \"$*\" in\n  *'pack-update --dry-run'*) echo '[pack-update] dry-run: 검증·게이트 통과(팩 1.1.0 반영 가능)';;\n  *pack-update*) printf 1.1.0 > '{r}/pack/.pack-version'; printf NEW > '{r}/pack/MASTER_DIRECTIVE.md';;\nesac\nexit 0\n",
                log = d.join("calls.log").display(),
                r = root.display()
            );
            std::fs::write(&ops.env.old_cys, script).unwrap();
            std::fs::set_permissions(&ops.env.old_cys, std::fs::Permissions::from_mode(0o755)).unwrap();
            let mut r = Runner::new(&upd, "0123456789abcdef0123456789abcdef", 1, &mut ops);
            r.fault = Fault::parse(spec);
            r.soft_kill = true;
            let o = r.run_pack();
            if case == "ok" {
                assert_eq!(o, Outcome::PackDone);
            } else {
                assert!(matches!(o, Outcome::Killed(..)), "{case}: {o:?}");
                if case == "partial" {
                    std::fs::write(root.join("pack/MASTER_DIRECTIVE.md"), "clobbered").unwrap(); // 도중 훼손(미커밋)
                }
                let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops);
                rec.soft_kill = true;
                assert_eq!(rec.recover(), Outcome::PackDone, "{case}");
            }
            let dir = std::fs::read_to_string(root.join("pack/MASTER_DIRECTIVE.md")).unwrap();
            let ver = std::fs::read_to_string(root.join("pack/.pack-version")).unwrap();
            match case {
                "partial" => assert_eq!((dir.as_str(), ver.as_str()), ("D1", "1.0.0"), "미커밋 = 사용자 트리 복원"),
                _ => assert_eq!((dir.as_str(), ver.as_str()), ("NEW", "1.1.0"), "{case}: 커밋된 팩 = 전진 완료(옛 지침 복원 0)"),
            }
            assert_eq!(super::super::journal::read(&upd).journal().unwrap().state, super::super::journal::State::PackDone);
            let left: Vec<_> = std::fs::read_dir(super::super::snapshot::backup_root(&upd)).map(|r| r.filter_map(|e| e.ok()).collect()).unwrap_or_default();
            assert!(left.is_empty(), "{case}: 팩 사본 정리(n2) {left:?}");
            if case == "ok" {
                let st: Value = serde_json::from_slice(&std::fs::read(d.join("counsel/updates.jsonl")).unwrap_or_default().split(|b| *b == b'\n').next().unwrap_or_default()).unwrap_or(Value::Null);
                assert_eq!(st["to"], "1.1.0", "n1: 팩 결과 to = 팩 판");
            }
            drop(_e);
            let _ = std::fs::remove_dir_all(&d);
        }
        assert!(pack_committed(Some("1.0.0"), "1.1.0") && !pack_committed(Some("1.0.0"), "1.0.0") && !pack_committed(None, "1.1.0") && !pack_committed(Some("1.0.0"), ""));
        assert_eq!(parse_pack_version("[pack-update] dry-run: 검증·게이트 통과(팩 1.2.3 반영 가능)").as_deref(), Some("1.2.3"));
    }

    /// ★5판(codex 4R M8-pro · Fable 4R n7) 종단: 같은 base 판의 pro_revision 전진(1.0.0/pro.1 → 1.0.0/pro.2) — 실 `Runner::run_pack`(실
    /// RealOps · pack_prepare 사본·적용 전 튜플) → PACK_APPLY 뒤 위임 `pack-update` 가 **실 `apply_pack_transactional`**(실 `.pack-journal`)
    /// 도중 죽음 → `Runner::recover` → 실 `recover_pack_at`(실 `recover_pack_journal` + 튜플 판정). 커밋 기록 전 사망(state) = 팩 되돌림 +
    /// 사용자 트리 복원 · pro.1 · 결과 deferred · 커밋 기록 뒤 사망(commit) = 전진 완료 · pro.2 · 새 지침 유지 · 결과 pack_ok(to = 팩 판).
    #[cfg(unix)]
    #[test]
    fn pack_recovery_pro_revision_advance_uses_commit_record_and_tuple() {
        use super::super::runner::{Fault, Outcome, Runner};
        use crate::pack::{PackState, PackStateRead};
        use std::os::unix::fs::PermissionsExt;
        let _l = crate::pack::PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let pro = |rev: u32| PackState { channel: "pro".into(), base_version: "1.0.0".into(), pro_revision: rev };
        for (at, committed) in [("state", false), ("commit", true)] {
            let (d, upd, root, mut ops) = recon_rig(&format!("pack-pro-{at}"));
            let pd = root.join("pack");
            let _e = crate::pack::EnvGuard::set(crate::pack::ENV_PACK_DIR, &pd);
            std::fs::write(pd.join(".pack-version"), "1.0.0").unwrap();
            crate::pack::write_pack_state(&pd, &pro(1)).unwrap();
            let script = format!(
                "#!/bin/sh\necho \"$@\" >> '{log}'\ncase \"$*\" in\n  *'pack-update --dry-run'*) echo '[pack-update] dry-run: 검증·게이트 통과(팩 1.0.0 반영 가능)';;\nesac\nexit 0\n",
                log = d.join("calls.log").display()
            );
            std::fs::write(&ops.env.old_cys, script).unwrap();
            std::fs::set_permissions(&ops.env.old_cys, std::fs::Permissions::from_mode(0o755)).unwrap();
            let mut r = Runner::new(&upd, "0123456789abcdef0123456789abcdef", 1, &mut ops);
            r.fault = Fault::parse("kill@PACK_APPLY:after");
            r.soft_kill = true;
            assert!(matches!(r.run_pack(), Outcome::Killed(..)), "{at}");
            // 위임 pack-update 가 실 트랜잭션 도중 죽음(실 .pack-journal 잔존)
            crate::pack::PACK_TXN_KILL.with(|k| k.set(Some(at)));
            let a = crate::pack::apply_pack_transactional(&[("lib/x.py", "NEW")], "1.0.0", &pro(2), None, || Ok(()));
            crate::pack::PACK_TXN_KILL.with(|k| k.set(None));
            assert!(a.is_err() && crate::pack::pack_journal_dir().join("index.json").is_file(), "{at}: 실 팩 저널 잔존");
            // 사용자 트리 변화: 커밋 = 새 팩이 갱신한 지침(RefreshUser 흉내 · 유지돼야 함) · 미커밋 = 도중 훼손(복원돼야 함)
            std::fs::write(pd.join("MASTER_DIRECTIVE.md"), if committed { "REFRESHED" } else { "clobbered" }).unwrap();
            let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops);
            rec.soft_kill = true;
            assert_eq!(rec.recover(), Outcome::PackDone, "{at}");
            let dir = std::fs::read_to_string(pd.join("MASTER_DIRECTIVE.md")).unwrap();
            let body = std::fs::read_to_string(pd.join("lib/x.py")).unwrap();
            let rev = match crate::pack::read_pack_state(&pd) {
                PackStateRead::Valid(st) => st.pro_revision,
                o => panic!("{at}: {o:?}"),
            };
            let st = std::fs::read_to_string(upd.join("state.json")).unwrap_or_default();
            let counsel = std::fs::read_to_string(d.join("counsel/updates.jsonl")).unwrap_or_default();
            drop(_e);
            let _ = std::fs::remove_dir_all(&d);
            assert!(!crate::pack::pack_journal_dir().exists() || !crate::pack::pack_journal_dir().join("index.json").exists(), "{at}: 팩 저널 정리");
            if committed {
                assert_eq!((body.as_str(), rev, dir.as_str()), ("NEW", 2, "REFRESHED"), "{at}: 전진 완료(사용자 트리 되돌림 0)");
                assert!(counsel.contains("pack_ok") && counsel.contains("\"to\":\"1.0.0\""), "{at}: 결과 = pack_ok · to = 팩 판 {counsel}");
            } else {
                assert_eq!((body.as_str(), rev, dir.as_str()), ("v1", 1, "D1"), "{at}: 팩 되돌림 + 사용자 트리 복원(혼합 팩 0)");
                assert!(st.contains("last_defer") && st.contains("되돌림") && !counsel.contains("pack_ok"), "{at}: 결과 = 보류(되돌림) {st}");
            }
        }
        assert!(pack_committed(Some("1.0.0#1"), "1.0.0#2") && !pack_committed(Some("1.0.0#1"), "1.0.0#1") && !pack_committed(Some("1.0.0#1"), "1.0.0#?"));
    }

    /// ★4판(codex 3R N2 종단): RB_VERIFIED 에서 죽은 롤백을 복구기(`Runner::recover` · 실 RealOps · 윈 기판 표지)가 이어 → `start_old` →
    /// **실 `post_verify`**(본부 소켓 `system.identify.daemon_pid` RPC → `hq_daemon_count` → V2) → RB_DONE. 이 사용자에게 `cysd` 이름 프로세스가
    /// 셋(본부 + 부서 둘)이어도 통과 · 본부 pid 가 cysd 가 아니면 V2 실패 → RB_FAILED.
    #[cfg(unix)]
    #[test]
    fn rb_verified_recovery_runs_real_post_verify_v2_against_hq_daemon_only() {
        use super::super::runner::{attempt_set_baseline, tests::Sim, Fault, Outcome, Runner};
        use std::os::unix::fs::PermissionsExt;
        let bi = super::super::buildinfo::build_info();
        let fake = fake_cysd_bin();
        let mut daemons: Vec<std::process::Child> = (0..3).map(|_| std::process::Command::new(&fake).arg("60").spawn().unwrap()).collect();
        let mut other = std::process::Command::new("/bin/sleep").arg("60").spawn().unwrap();
        for _ in 0..60 {
            if daemons.iter().all(|k| hq_daemon_count(&json!({"daemon_pid": k.id()})) == 1) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(daemons.iter().all(|k| hq_daemon_count(&json!({"daemon_pid": k.id()})) == 1), "가짜 cysd 3개가 살아 있어야 시험이 성립");
        for (hq_pid, want_ok, tag) in [(daemons[0].id(), true, "n2e-hq"), (other.id(), false, "n2e-notcysd")] {
            let (d, upd, root, mut ops) = recon_rig(tag);
            ops.env.os = Os::Win;
            std::fs::create_dir_all(&ops.env.install_dir).unwrap();
            std::fs::write(ops.env.install_dir.join("cys.exe"), b"EXE").unwrap();
            let mark = super::super::snapshot::sha256_file(&ops.env.install_dir.join("cys.exe")).unwrap().0;
            let script = format!(
                "#!/bin/sh\necho \"$@\" >> '{log}'\ncase \"$1\" in\n  build-info) echo '{bi}';;\n  doctor) echo '{{\"items\":[]}}';;\nesac\nexit 0\n",
                log = d.join("calls.log").display(),
                bi = json!({"release_seq": bi.release_seq, "build_id": bi.build_id, "target": bi.target, "features": bi.features})
            );
            std::fs::write(&ops.env.old_cys, script).unwrap();
            std::fs::set_permissions(&ops.env.old_cys, std::fs::Permissions::from_mode(0o755)).unwrap();
            let build_id = bi.build_id.clone();
            ops.env.rpc = Box::new(move |m, _| match m {
                "system.identify" => Ok(json!({"daemon_pid": hq_pid, "build_id": build_id})),
                "system.ping" => Ok(json!({})),
                "org.status" => Ok(json!({"surfaces": []})),
                "schedule.status" => Ok(json!({"jobs": []})),
                other => Err(format!("rpc {other}")),
            });
            // 러너: V3 실패 → 롤백 → RB_VERIFIED 기록 직후 죽음
            let mut sim = Sim::new(Os::Win);
            let mut r = Runner::new(&upd, "0123456789abcdef0123456789abcdef", 1, &mut sim);
            r.fault = Fault::parse("verify_v3,kill@RB_VERIFIED:after");
            r.soft_kill = true;
            assert!(matches!(r.run(), Outcome::Killed(..)), "{tag}");
            let pk = PackId { version: bi.bundled_pack.version.clone(), digest: bi.bundled_pack.digest.clone() };
            write_pack_id(&root, &pk);
            let b0 = Baseline {
                user: verify::collect_user_tree(&root).unwrap(),
                features: bi.features.iter().cloned().collect(),
                pack: pk,
                platform_mark: mark.clone(),
                ..Default::default()
            };
            attempt_set_baseline(&upd, "0123456789abcdef0123456789abcdef", json!(b0)).unwrap();
            let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops);
            rec.soft_kill = true;
            let o = rec.recover();
            let st = super::super::journal::read(&upd).journal().unwrap().state;
            if want_ok {
                assert!(matches!(o, Outcome::RolledBack(_)), "{tag}: {o:?}");
                assert_eq!(st, super::super::journal::State::RbDone, "{tag}");
            } else {
                assert!(matches!(&o, Outcome::RollbackFailed(f) if f.step == "V2"), "{tag}: 본부 pid 가 cysd 아님 = V2 실패 {o:?}");
                assert_eq!(st, super::super::journal::State::RbFailed, "{tag}");
            }
            assert!(calls(&d).iter().any(|c| c.starts_with("rotate --skip-drain")), "{tag}: start_old 실행");
            let _ = std::fs::remove_dir_all(&d);
        }
        for k in daemons.iter_mut().chain(std::iter::once(&mut other)) {
            let _ = k.kill();
            let _ = k.wait();
        }
    }

    /// ★4판(codex 3R N3′ 반례): 지난 시도(told)의 기록·스냅샷이 남은 채 새 시도가 S3 에서 죽고 저널이 손상 → 복구기는 지난 시도의 옛
    /// 스냅샷으로 되돌리지 **않는다**(이번 시도 = S1 에 새로 쓴 기록 · 스냅샷 전) — 복원 0 · 정지 0. 뮤턴트 U2-ATTEMPT(S1 기록 생략) = 적색.
    #[cfg(unix)]
    #[test]
    fn stale_attempt_from_previous_txn_is_never_a_restore_source() {
        use super::super::runner::{attempt_begin, attempt_note_snapshot, tests::Sim, Fault, Outcome, Runner};
        let (d, upd, root, mut ops) = recon_rig("recon-stale");
        ops.judge_is_old = Some(true);
        // 지난 시도: 기록 + 옛 스냅샷(내용 ancient) — 종결 뒤 지우기 전에 죽은 것처럼 남김
        std::fs::write(root.join("pack/lib/x.py"), "ancient").unwrap();
        let old_snap = super::super::snapshot::backup_root(&upd).join("8-told");
        super::super::snapshot::take(&root, &old_snap.join("cys"), &RealOps::cys_filter).unwrap();
        let told = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"; // ★후속 2판: 시도 토큰 = 소문자 32-hex 만(형식 밖 = 원천 아님)
        attempt_begin(&upd, told).unwrap();
        attempt_note_snapshot(&upd, told, &old_snap.to_string_lossy()).unwrap();
        std::fs::write(root.join("pack/lib/x.py"), "live").unwrap();
        // 새 시도: S3(Quiesced) 직후 죽음 → 저널 손상
        let mut sim = Sim::new(Os::Mac);
        let mut r = Runner::new(&upd, "0123456789abcdef0123456789abcdef", 1, &mut sim);
        r.fault = Fault::parse("kill@S3_QUIESCED:after");
        r.soft_kill = true;
        let o = r.run();
        assert!(matches!(o, Outcome::Killed(..)), "{o:?}");
        corrupt_journal(&upd);
        let mut rec = Runner::new(&upd, "fedcba9876543210fedcba9876543210", 2, &mut ops);
        rec.soft_kill = true;
        assert_eq!(rec.recover(), Outcome::Nothing);
        assert_eq!(std::fs::read_to_string(root.join("pack/lib/x.py")).unwrap(), "live", "지난 시도 스냅샷으로 되돌리지 않음");
        assert!(calls(&d).is_empty(), "정지·재기동 0: {:?}", calls(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★5판(codex 4R MINOR 6·7): 팩 공간식(전개×2 + 사용자 사본 + 예약 · 판독 불가 = 보류) · 지난 종결 트랜잭션 사본 정리 재시도(지금 txn 보존).
    #[test]
    fn pack_space_verdict_and_backup_sweep() {
        let r = super::super::snapshot::RESERVE_BYTES;
        assert!(pack_space_verdict(Some(r + 300), 100, 100).is_ok());
        assert!(pack_space_verdict(Some(r + 299), 100, 100).unwrap_err().contains("공간 부족"));
        assert!(pack_space_verdict(None, 0, 0).is_err());
        let d = std::env::temp_dir().join(format!("cys-u2-sweep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let b = super::super::snapshot::backup_root(&d);
        for n in ["pack-old1/user", "pack-cur/user", "9-txn"] {
            std::fs::create_dir_all(b.join(n)).unwrap();
        }
        pack_backup_sweep(&d, "cur");
        assert!(!b.join("pack-old1").exists() && b.join("pack-cur").exists() && b.join("9-txn").exists(), "팩 사본만 · 지금 txn 보존");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★5판(Fable 4R M9 · N3′ 새 판 갈래): 재구성이 되돌리지 않을 「벤더 갱신된 미수정 지침」 = 기준선 pristine ∩ 지금 pristine(실
    /// `install_into` 로 갱신) · 사용자 수정본·기준선 없음 = 빈 집합(대조·복원 대상).
    #[test]
    fn refreshed_user_files_is_baseline_pristine_still_matching_new_manifest() {
        let d = std::env::temp_dir().join(format!("cys-u2-refreshed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let pack = d.join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        let (w, c) = ("directives/WORKER_DIRECTIVE.md", "directives/CSO_DIRECTIVE.md");
        let install = |items: &[(&str, &str)], ver: &str| {
            crate::pack::install_into(pack.clone(), items.iter().copied(), false, ver, false, false, crate::pack::PackScope::Base, None, None).unwrap();
        };
        install(&[(w, "W-OLD\n"), (c, "C-OLD\n")], "1.0.0");
        std::fs::write(pack.join(c), "C-MINE\n").unwrap();
        let b0 = Baseline { user: verify::collect_user_tree(&d).unwrap(), ..Default::default() };
        install(&[(w, "W-NEW\n"), (c, "C-NEW\n")], "1.1.0");
        let a = Attempt { txn_id: "t".into(), lineage: vec!["t".into()], snapshot_dir: None, baseline: Some(json!(b0)), ended: false, journal: None };
        assert_eq!(refreshed_user_files(&d, &a), [format!("pack/{w}")].into_iter().collect::<BTreeSet<_>>());
        let none = Attempt { baseline: None, ..a };
        assert!(refreshed_user_files(&d, &none).is_empty(), "기준선 없음 = 보호 0(전부 대조)");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★3판 N3 / 4판 n3·n4·m4: 트리 단계 단위 — 일치 = 무변경·정지 0 · 어긋난 팩만 복원·app-notify 무접촉 · 팩 임시 자리 = 대조 밖 ·
    /// 정지 실패 = 복원 0 · 같은 초 두 재구성 = 다른 격리 자리.
    #[test]
    fn reconstruct_compares_then_restores_only_mismatched_pack() {
        let d = std::env::temp_dir().join(format!("cys-u2-recon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (upd, root) = (d.join("update"), d.join("cys"));
        for (p, b) in [("pack/lib/x.py", "v1"), ("local/me.md", "mine"), ("update/app-notify.json", "N0"), ("update/app-notify.lock", "L0")] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), b).unwrap();
        }
        std::fs::create_dir_all(&upd).unwrap();
        let snap = super::super::snapshot::backup_root(&upd).join("8-tnow").join("cys");
        super::super::snapshot::take(&root, &snap, &RealOps::cys_filter).unwrap();
        let mut stops = 0;
        assert_eq!(reconstruct_trees(&upd, &root, &snap, &reconstruct_protected, &mut || { stops += 1; Ok(()) }).unwrap(), false);
        assert_eq!(stops, 0);
        std::fs::write(root.join("pack/lib/x.py"), "v2-new").unwrap();
        std::fs::write(root.join("update/app-notify.json"), "N1").unwrap();
        std::fs::write(root.join("update/app-notify.lock"), "L1").unwrap();
        std::fs::create_dir_all(root.join(".pack-download")).unwrap();
        std::fs::write(root.join(".pack-download/pack.tar.gz"), "tmp").unwrap();
        assert_eq!(reconstruct_trees(&upd, &root, &snap, &reconstruct_protected, &mut || { stops += 1; Ok(()) }).unwrap(), true);
        assert_eq!(stops, 1, "복원 전 데몬 정지 1회");
        assert_eq!(std::fs::read_to_string(root.join("pack/lib/x.py")).unwrap(), "v1");
        assert_eq!(std::fs::read_to_string(root.join("local/me.md")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(root.join("update/app-notify.json")).unwrap(), "N1", "app-notify 무접촉");
        assert_eq!(std::fs::read_to_string(root.join("update/app-notify.lock")).unwrap(), "L1", ".lock 복원 금지");
        assert!(root.join(".pack-download/pack.tar.gz").exists(), "팩 임시 자리 무접촉");
        std::fs::write(root.join(".pack-download/pack.tar.gz"), "tmp2").unwrap();
        assert_eq!(reconstruct_trees(&upd, &root, &snap, &reconstruct_protected, &mut || { stops += 1; Ok(()) }).unwrap(), false, "n4: 임시 내려받기만 다름 = 어긋남 아님");
        assert_eq!(stops, 1);
        std::fs::write(root.join("pack/lib/x.py"), "v3").unwrap();
        assert!(reconstruct_trees(&upd, &root, &snap, &reconstruct_protected, &mut || Err(fail(ErrCode::RotateFailed, "S7", "x"))).is_err());
        assert_eq!(std::fs::read_to_string(root.join("pack/lib/x.py")).unwrap(), "v3", "정지 못 하면 덮지 않음");
        std::fs::write(root.join("pack/lib/new1.py"), "a").unwrap();
        reconstruct_trees(&upd, &root, &snap, &reconstruct_protected, &mut || Ok(())).unwrap();
        std::fs::write(root.join("pack/lib/new1.py"), "b").unwrap();
        reconstruct_trees(&upd, &root, &snap, &reconstruct_protected, &mut || Ok(())).unwrap();
        assert_eq!(std::fs::read_dir(upd.join("rb-quarantine")).unwrap().count(), 2, "m4: 같은 초 두 재구성의 격리본(new1.py) = 자리 2개(덮어쓰기 0)");
        assert_ne!(super::super::clock::unique_key(), super::super::clock::unique_key());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★2판 C13: 재구성 복원 원천 = 그 판의 스냅샷 중 두 뿌리가 검증되는 최신 것(손상·다른 판 제외).
    #[test]
    fn latest_verified_snapshot_skips_corrupt_and_other_seq() {
        let d = std::env::temp_dir().join(format!("cys-u2-lvs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let src = d.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("a"), "1").unwrap();
        let root = super::super::snapshot::backup_root(&d);
        for name in ["8-old", "8-new", "9-x"] {
            for r in ["state", "cys"] {
                super::super::snapshot::take(&src, &root.join(name).join(r), &|_| true).unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::fs::write(root.join("8-new/cys/files/a"), "X").unwrap(); // 최신 것 손상
        assert_eq!(latest_verified_snapshot(&d, 8), Some(root.join("8-old")));
        assert_eq!(latest_verified_snapshot(&d, 9), Some(root.join("9-x")));
        assert_eq!(latest_verified_snapshot(&d, 7), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★3판 M4: pack-update --dry-run 판독 — 반영 가능 · 이미 최신 · 본체 대기(binary-too-old = 정상) · 그 밖 = 실패.
    #[test]
    fn pack_dry_run_parse() {
        assert_eq!(parse_pack_dry_run(true, "[pack-update] dry-run: 검증·게이트 통과(팩 1.2 반영 가능)", ""), Some(true));
        assert_eq!(parse_pack_dry_run(true, "[pack-update] 이미 최신 — 반영 0", ""), Some(false));
        assert_eq!(parse_pack_dry_run(false, "", "오류: binary-too-old"), Some(false));
        assert_eq!(parse_pack_dry_run(false, "", "서명 실패"), None);
        assert_eq!(parse_pack_dry_run(true, "???", ""), None);
    }

    /// ★3판 N2: 부서 데몬처럼 cysd 이름 프로세스가 여럿이어도 V2 = 본부 소켓이 밝힌 pid 1개만 센다 · 죽은 pid·다른 이름·응답 없음 = 0.
    #[cfg(unix)]
    #[test]
    fn v2_counts_only_the_hq_daemon_identified_by_socket() {
        let fake = fake_cysd_bin();
        let mut kids: Vec<std::process::Child> = (0..2).map(|_| std::process::Command::new(&fake).arg("30").spawn().unwrap()).collect();
        // 부하 중엔 exec 직후 이름이 늦게 보인다(전수 병렬 1회 적색) — 3초까지 기다린다
        let mut n = 0;
        for _ in 0..60 {
            n = hq_daemon_count(&json!({"daemon_pid": kids[0].id()}));
            if n == 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(n, 1, "가짜 cysd 2개 있어도 본부 1");
        assert_eq!(hq_daemon_count(&json!({})), 0, "응답 없음");
        let sleeper = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
        assert_eq!(hq_daemon_count(&json!({"daemon_pid": sleeper.id()})), 0, "이름 cysd 아님");
        for k in kids.iter_mut().chain(std::iter::once(&mut { sleeper })) {
            let _ = k.kill();
            let _ = k.wait();
        }
        assert_eq!(hq_daemon_count(&json!({"daemon_pid": kids[1].id()})), 0, "죽은 pid");
    }

    /// ★cysr-118-a2-sigformat: 실 발행물 A2 `.sig` 꼴(minisign 서명 텍스트의 base64 겉포장 · tauri 번들러 · 1.1.8 윈 실기 17:07
    /// 「설치기 A2 서명 불일치」) = 윈 자동 갱신 A2 경로 전부 통과 — ⓐ 롤백 자산 보관소 채우기(설치판 seq 8 · [`fill_installer_dir`] →
    /// [`verify_installer_dir_with`]) ⓑ S2 후보 서명 검증 → stage 에 그대로 둠 ⓒ S9b stage 설치기 재검증 ⓓ S11 보존(`installers/9` 재검증).
    /// 수정 전 = ⓐ 「받은 자산 — … A2 서명 불일치」 · ⓑ 「A2 서명 불일치」(S2 · `update.win_a2_sig_bad`).
    /// ⓑ 는 S2 앞단 ⑫ 채우기를 시험 스위치 U2-S2FILL 로 건너뛴다 — 로컬 빌드 release_seq = 0 = 보관소 본문 없음(⑫ 배선 = 따로 시험).
    #[cfg(unix)]
    #[test]
    fn win_a2_sig_in_tauri_base64_form_passes_s2_reverify_and_preserve() {
        use crate::update::feed::fixture::{body_json, NOW};
        use crate::update::keys::testkit::Keys;
        use base64::Engine;
        let _l = super::super::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let b64 = base64::engine::general_purpose::STANDARD;
        let wrap = |s: &[u8]| b64.encode(s).into_bytes();
        let k = Keys::new();
        let (d, upd, _root, mut ops) = recon_rig("a2-tauri");
        std::fs::write(d.join("kr.json"), k.keyring_json()).unwrap();
        let _e = (
            crate::pack::EnvGuard::set("CYS_UPDATE_TEST_KEYRING", d.join("kr.json")),
            crate::pack::EnvGuard::set("CYS_UPDATE_NOW", NOW.to_string()),
        );
        // ⓐ 보관소 채우기(설치판 seq 8) — 행 A2 서명 = 감싼 꼴
        let (bb8, sig8, setup8, a2_8, url8, sig_url8) = archive_fixture(&k);
        let a2_8 = wrap(&a2_8);
        assert!(!a2_8.starts_with(b"untrusted comment:"), "픽스처 = 겉포장 꼴");
        let get_feed = |rel: &str| match rel {
            "cysr/releases/8.json" => Ok(bb8.clone()),
            "cysr/releases/8.json.minisig" => Ok(sig8.clone()),
            _ => Err(format!("없음 {rel}")),
        };
        let get_asset = |u: &str, _m: u64| if u == url8 { Ok(setup8.clone()) } else if u == sig_url8 { Ok(a2_8.clone()) } else { Err(format!("없음 {u}")) };
        let kr = k.keyring();
        let r = fill_installer_dir(&upd, 8, &kr, &get_feed, &get_asset);
        assert_eq!(r, Ok(true), "ⓐ 보관소 채우기 = 감싼 꼴 A2 서명 수용");
        assert!(verify_installer_dir(&upd.join("installers/8"), 8, true).is_ok(), "ⓐ installers/8 재검증");
        // ⓑ S2 — 후보(seq 9) 서명 본문 · 행(설치기 sha256·크기 · a2_sig_url · payload_manifest) · stage 에 받아 둔 설치기
        let _m = crate::pack::EnvGuard::set("CYS_U1_MUTANT", "U2-S2FILL");
        let t1 = "0123456789abcdef0123456789abcdef";
        let new_sig_url = "https://github.com/oogisoogi/cys-ro/releases/download/v1.1.9/cysr_1.1.9_x64-setup.exe.sig";
        let setup = b"MZ-setup-9".to_vec();
        let mut body = body_json(&k, 9);
        for a in body["assets"].as_object_mut().unwrap().values_mut() {
            a["sha256"] = json!(crate::update::feed::sha256_hex(&setup));
        }
        let bb = body.to_string().into_bytes();
        ops.env.os = Os::Win;
        ops.cand.release_b64 = Some(b64.encode(&bb));
        ops.cand.release_sig_b64 = Some(b64.encode(k.u.sign(&bb)));
        ops.cand.asset.sha256 = crate::update::feed::sha256_hex(&setup);
        ops.cand.asset.size = setup.len() as u64;
        ops.cand.asset.a2_sig_url = Some(new_sig_url.into());
        ops.cand.asset.payload_manifest = Some(vec![crate::update::feed::PayloadEntry { path: "cys.exe".into(), size: 1, sha256: "aa".repeat(32) }]);
        let stage = upd.join("stage").join(t1);
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::write(stage.join(SETUP), &setup).unwrap();
        let sig = wrap(&k.a2.sign(&setup));
        let sg = sig.clone();
        ops.asset_get = Some(Box::new(move |u: &str, _m: u64| if u == new_sig_url { Ok(sg.clone()) } else { Err(format!("없음 {u}")) }));
        let mut j = super::super::journal::Journal::new(t1, 1);
        let r = ops.fetch(&mut j);
        assert!(r.is_ok(), "ⓑ S2 = 감싼 꼴 A2 서명 수용: {r:?}");
        assert_eq!(std::fs::read(stage.join(SETUP_SIG)).unwrap(), sig, "ⓑ 받은 서명 그대로 stage 에");
        // ⓒ S9b 재검증 · ⓓ S11 보존
        assert!(ops.verify_stage_installer(&j).is_ok(), "ⓒ S9b 재검증");
        let p = ops.preserve_release(&j);
        assert!(p.is_ok(), "ⓓ S11 보존: {p:?}");
        assert!(verify_installer_dir(&upd.join("installers/9"), 9, true).is_ok(), "ⓓ installers/9 재검증");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★2판 C10: installers/<seq>/ = 쓸 때마다 재검증 — U 서명 본문 · seq · 설치기 sha256 = 본문 행 · A2 서명. 임의 파일·변조 = 거부.
    #[test]
    fn installer_dir_is_reverified_on_every_use() {
        use crate::update::feed::fixture::body_json;
        use crate::update::keys::testkit::Keys;
        let k = Keys::new();
        let kr = k.keyring();
        let d = std::env::temp_dir().join(format!("cys-u2-inst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let setup = b"MZ-setup".to_vec();
        let mut body = body_json(&k, 8);
        for a in body["assets"].as_object_mut().unwrap().values_mut() {
            a["sha256"] = json!(crate::update::feed::sha256_hex(&setup));
        }
        let bb = body.to_string().into_bytes();
        let sig = k.u.sign(&bb);
        std::fs::write(d.join(SETUP), &setup).unwrap();
        std::fs::write(d.join(SETUP_SIG), k.a2.sign(&setup)).unwrap();
        let v = verify_installer_dir_with(&d, 8, true, &bb, &sig, &kr).unwrap();
        assert_eq!(v.setup_sha256.as_deref(), Some(crate::update::feed::sha256_hex(&setup).as_str()));
        assert!(verify_installer_dir_with(&d, 9, true, &bb, &sig, &kr).unwrap_err().contains("seq"), "폴더 seq 다름");
        assert!(verify_installer_dir_with(&d, 8, true, &bb, &k.f.sign(&bb), &kr).is_err(), "U 아닌 키 서명");
        std::fs::write(d.join(SETUP), b"MZ-evil").unwrap();
        assert!(verify_installer_dir_with(&d, 8, true, &bb, &sig, &kr).unwrap_err().contains("sha256"), "임의 설치기");
        std::fs::write(d.join(SETUP), &setup).unwrap();
        std::fs::write(d.join(SETUP_SIG), k.u.sign(&setup)).unwrap();
        assert!(verify_installer_dir_with(&d, 8, true, &bb, &sig, &kr).unwrap_err().contains("A2"), "A2 아닌 서명");
        assert!(verify_installer_dir_with(&d, 8, false, &bb, &sig, &kr).is_ok(), "본문만(맥·매니페스트) = 설치기 무관");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tree_sha_changes_with_content_and_links() {
        let d = std::env::temp_dir().join(format!("cys-u2-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::write(d.join("a/f"), "1").unwrap();
        let h1 = tree_sha(&d).unwrap();
        std::fs::write(d.join("a/f"), "2").unwrap();
        let h2 = tree_sha(&d).unwrap();
        assert_ne!(h1, h2);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("f", d.join("a/l")).unwrap();
            assert_ne!(tree_sha(&d).unwrap(), h2);
        }
    }
}
