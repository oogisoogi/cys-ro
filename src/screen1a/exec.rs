//! 1a 실행기(맥) — 실행기 소유 텍스트 편집기 인스턴스 하나 · 실행기가 연 저장 안 한 새 문서 본문에 끼워 넣기만.
//! 못 읽으면 늘 실행 0 쪽: 접근성 권한 없음 · 인스턴스·창을 못 엶 · 창 번호 차집합 ≠ 1 · 같은 제목 창 둘 · AXDocument 있음 · 선택 길이 ≠ 0 ·
//! 허용 삼중항(AXTextArea · 하위 역할 없음 · AXSelectedText) 밖 · 계획 시한·형식 어긋남 · 멈춤 = 모두 실행 0 + 한 줄 보고.
use super::ax::El;
use super::plan;
use super::policy::{self, ReadWin, Verdict};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const APP_NAME: &str = "TextEdit";
/// 실행기 인스턴스 한정 인자(이 프로세스의 인자 영역만 · 사용자 기본값 파일은 안 건드림) — iCloud 자동 저장이 켜진 맥에서는 저장 안 한 새 문서도
/// 몇 초 안에 iCloud 폴더로 나간다(12-19 실기 실측) → 새 문서를 구름에 저장하지 않음 · 앱 상태 되살리기 끔 · 끝낼 때 창 남기지 않음.
/// 인자 없이 뜬 텍스트 편집기(사용자 것 포함)는 1a 대상이 아니다(실행기 소유 pid 만).
pub const INSTANCE_ARGS: [&str; 6] = ["-NSDocumentSaveNewDocumentsToCloud", "NO", "-ApplePersistenceIgnoreState", "YES", "-NSQuitAlwaysKeepsWindows", "NO"];
/// 카드 유효 시간 — 지나면 무응답 = 실행 0.
pub const CARD_TTL: Duration = Duration::from_secs(120);
const CONFIRM_WITHIN: Duration = Duration::from_millis(500);

/// 계획기(제품 = claude -p · 시험 = 고정 계획 주입).
pub trait Planner: Send {
    fn plan(&mut self, user_json: &str, stop: &AtomicBool) -> Result<plan::Out, plan::Err>;
    /// 다음 명령 예비 데우기 — 명령이 끝난 뒤(재는 길 밖) 부른다.
    fn warm(&mut self) {}
}

/// 제품 계획기 — 데운 예비 하나.
pub struct Claude {
    bin: std::path::PathBuf,
    work: std::path::PathBuf,
    config_dir: String,
    spare: Option<plan::Warm>,
}
impl Claude {
    pub fn new(bin: std::path::PathBuf, work: std::path::PathBuf, config_dir: String) -> Claude {
        // 환경 검사를 예비를 띄우기 전에(과금 길이면 프로세스 0)
        let env: Vec<(String, String)> = std::env::vars().collect();
        let spare = if plan::billing_env(&env).is_some() { None } else { plan::Warm::spawn(&bin, &work, &config_dir).ok() };
        Claude { bin, work, config_dir, spare }
    }
}
impl Planner for Claude {
    fn plan(&mut self, user_json: &str, stop: &AtomicBool) -> Result<plan::Out, plan::Err> {
        let env: Vec<(String, String)> = std::env::vars().collect();
        if let Some(k) = plan::billing_env(&env) {
            return Err(plan::Err::Billing(k));
        }
        let spare = self.spare.take().and_then(|mut w| if w.alive() { Some(w) } else { None });
        let w = match spare {
            Some(w) => w,
            None => plan::Warm::spawn(&self.bin, &self.work, &self.config_dir).map_err(|e| plan::Err::Closed(e.to_string()))?,
        };
        w.ask(user_json, stop)
    }
    fn warm(&mut self) {
        let env: Vec<(String, String)> = std::env::vars().collect();
        if self.spare.is_none() && plan::billing_env(&env).is_none() {
            self.spare = plan::Warm::spawn(&self.bin, &self.work, &self.config_dir).ok(); // 다음 명령 예비(새 대화)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Done { line: String },
    Card { token: String, where_: String, what: String, why: String },
    Stop { line: String },
    Off { line: String },
}

#[derive(Debug, Clone, Default)]
pub struct Timing {
    pub plan_ms: u64,
    pub exec_ms: u64,
    pub confirm_ms: u64,
    pub total_ms: u64,
}

struct Pending {
    token: String,
    pid: i32,
    win_no: u32,
    texts: Vec<String>,
    at: Instant,
    snap: Snap,
}

/// 카드 때 묶인 창 모습(설계 2-㉤ 「확인 뒤 다시 읽기」 · VERIFY-IMPL-1 M6) — 제목 · 본문 해시 · 선택 범위(위치·길이). 못 읽은 칸 = None.
#[derive(Debug, Clone, PartialEq)]
pub struct Snap {
    pub title: String,
    pub body: Option<u64>,
    pub range: Option<(isize, isize)>,
}

/// 카드 수락 판정(순수) — 카드 때와 지금이 제목·본문·커서 모두 같아야. 하나라도 못 읽었거나 다르면 Err(승인 폐기).
pub fn card_valid(at_card: &Snap, now: &Snap) -> Result<(), String> {
    if at_card.body.is_none() || at_card.range.is_none() || now.body.is_none() || now.range.is_none() {
        return Err("본문·커서를 못 읽어".into());
    }
    if at_card.title != now.title {
        return Err(format!("창 제목이 바뀌어(「{}」→「{}」)", at_card.title, now.title));
    }
    if at_card.body != now.body {
        return Err("본문이 바뀌어".into());
    }
    if at_card.range != now.range {
        return Err("커서 자리가 바뀌어".into());
    }
    Ok(())
}

/// 지금 묶인 창 모습 — precheck(창 신원·㉠1·㉠4)를 지난 뒤에만.
fn snap_of(pid: i32, win_no: u32) -> Result<Snap, String> {
    let (_, b, title) = precheck(pid, win_no)?;
    Ok(Snap { title, body: b.str("AXValue").map(|v| hash(&v)), range: b.range("AXSelectedTextRange").map(|r| (r.location, r.length)) })
}

/// 실행기 상태(앱 안 하나).
pub struct Engine {
    pub owned_pid: Option<i32>,
    last: Option<(u32, u64)>, // (실행기가 연 창 번호, 마지막으로 남긴 본문 해시)
    pending: Option<Pending>,
    planner: Box<dyn Planner>,
    pub off: Option<String>,
    pub ledger: Option<std::path::PathBuf>,
    seq: u64,
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

pub fn app_pids() -> Vec<i32> {
    pgrep_pids().unwrap_or_default()
}

/// pgrep 결과 해석(순수) — 종료 코드 1 = 없음(빈 목록) · 0 = 목록 · 그 밖(오류·신호) = Err. 오류를 「없음」 으로 읽지 않는다(VERIFY-IMPL-1 B1).
pub fn parse_pgrep(code: Option<i32>, stdout: &str) -> Result<Vec<i32>, String> {
    let pids: Vec<i32> = stdout.split_whitespace().filter_map(|s| s.parse().ok()).collect();
    match code {
        Some(1) if pids.is_empty() => Ok(pids),
        Some(0) if !pids.is_empty() => Ok(pids),
        c => Err(format!("pgrep 결과를 못 믿음(종료 코드 {c:?} · pid {}개)", pids.len())),
    }
}

fn pgrep_pids() -> Result<Vec<i32>, String> {
    let o = crate::hidden_command("/usr/bin/pgrep").args(["-x", APP_NAME]).output().map_err(|e| format!("pgrep 실패({e})"))?;
    parse_pgrep(o.status.code(), &String::from_utf8_lossy(&o.stdout))
}

/// 실행기 소유 인스턴스의 명령줄인가(순수) — 실행 파일이 텍스트 편집기 ∧ INSTANCE_ARGS 여섯(쌍 셋)이 그대로 다 있음.
pub fn args_owned(args: &str) -> bool {
    let t: Vec<&str> = args.split_whitespace().collect();
    t.first().is_some_and(|exe| exe.ends_with(&format!("/{APP_NAME}"))) && INSTANCE_ARGS.chunks(2).all(|kv| t.windows(2).any(|w| w == kv))
}

fn ps_args(pid: i32) -> Option<String> {
    let o = crate::hidden_command("/bin/ps").args(["-ww", "-o", "args=", "-p", &pid.to_string()]).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// 소유로 삼아도 되는 pid 인가(채택·재사용 모두) — 명령줄을 못 읽거나 인자가 하나라도 없으면 아니다.
fn is_owned(pid: i32) -> bool {
    ps_args(pid).is_some_and(|a| args_owned(&a))
}

/// 띄운 뒤 새 pid 고르기(순수) — 열기 전 집합과의 차집합 ∧ 명령줄에 INSTANCE_ARGS. 0 = 아직(기다림) · 1 = 그것 · 2 이상 = Err.
pub fn pick_new(before: &[i32], after: &[i32], args_of: &dyn Fn(i32) -> Option<String>) -> Result<Option<i32>, String> {
    let new: Vec<i32> = after.iter().copied().filter(|p| !before.contains(p)).filter(|&p| args_of(p).is_some_and(|a| args_owned(&a))).collect();
    match new.len() {
        0 => Ok(None),
        1 => Ok(Some(new[0])),
        _ => Err("새 인스턴스가 둘 이상".into()),
    }
}

/// 창 번호 목록.
pub fn windows(pid: i32) -> Vec<(u32, El)> {
    El::app(pid).list("AXWindows").into_iter().filter_map(|w| w.window_number().map(|n| (n, w))).collect()
}

/// 창 번호 목록(엄격) — 번호를 못 읽은 창이 하나라도 있으면 Err(조용히 빠진 창을 「새 창」 으로 오인하지 않음 · m8).
fn windows_strict(pid: i32) -> Result<Vec<u32>, String> {
    let raw = El::app(pid).list("AXWindows");
    let nos: Vec<u32> = raw.iter().filter_map(|w| w.window_number()).collect();
    if nos.len() != raw.len() {
        return Err(format!("창 번호를 못 읽은 창이 있음({}/{})", nos.len(), raw.len()));
    }
    Ok(nos)
}

/// 새 문서 메뉴 항목 = 단축 글자 N · 수식키 ⌘ 만(AXMenuItemCmdModifiers 0) — 제목 글자(언어마다 다름)로 찾지 않는다 · 정확히 하나여야.
fn new_doc_item(pid: i32) -> Result<El, String> {
    let bar = El::app(pid).el("AXMenuBar").ok_or("메뉴 막대를 못 읽음")?;
    let items = bar.find_all(4, 8, &|e| e.role() == "AXMenuItem" && e.str("AXMenuItemCmdChar").as_deref() == Some("N") && e.num("AXMenuItemCmdModifiers") == Some(0));
    match items.len() {
        1 => Ok(items.into_iter().next().unwrap()),
        n => Err(format!("새 문서 메뉴 항목 {n}개")),
    }
}

/// 실행기 소유 인스턴스(살아 있으면 다시 씀 · 아니면 새로 뒤에서 띄움 — 새 pid 가 정확히 하나여야).
pub fn launch_instance() -> Result<i32, String> {
    let before = pgrep_pids().map_err(|e| format!("{e} — 띄우지 않음"))?;
    let st = crate::hidden_command("/usr/bin/open").args(["-n", "-g", "-a", APP_NAME, "--args"]).args(INSTANCE_ARGS).status().map_err(|e| e.to_string())?;
    if !st.success() {
        return Err("앱을 못 띄움".into());
    }
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(6) {
        let after = match pgrep_pids() {
            Ok(a) => a,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
        };
        match pick_new(&before, &after, &ps_args)? {
            None => std::thread::sleep(Duration::from_millis(50)),
            Some(p) => {
                // 메뉴 막대가 접근성에 뜰 때까지
                while t0.elapsed() < Duration::from_secs(6) {
                    if new_doc_item(p).is_ok() {
                        return Ok(p);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                return Err("새 인스턴스 메뉴를 못 읽음".into());
            }
        }
    }
    Err("새 인스턴스가 안 뜸".into())
}

/// 새 문서 창 열기 — 판정 = 누름 반환값이 아니라 **창 번호 차집합이 정확히 1**(0 이거나 2 이상 = 실패).
pub fn open_window(pid: i32) -> Result<u32, String> {
    open_window_s(pid, &AtomicBool::new(false))
}

/// 멈춤 문구 — 멈춤이 눌린 뒤 접근성 동작 0(누름 전·읽기 사이마다 본다 · 접근성 호출 하나는 시한 0.5초로 끊김).
const STOPPED: &str = "멈춤 — 아무것도 하지 않았어요.";

fn open_window_s(pid: i32, stop: &AtomicBool) -> Result<u32, String> {
    let before: Vec<u32> = windows_strict(pid)?;
    if stop.load(Ordering::SeqCst) {
        return Err(STOPPED.into());
    }
    let item = new_doc_item(pid)?;
    if stop.load(Ordering::SeqCst) {
        return Err(STOPPED.into());
    }
    let _ = item.press();
    let t0 = Instant::now();
    loop {
        if stop.load(Ordering::SeqCst) {
            return Err(STOPPED.into());
        }
        let now = match windows_strict(pid) {
            Ok(v) => v,
            Err(_) if t0.elapsed() < Duration::from_secs(3) => {
                std::thread::sleep(Duration::from_millis(30)); // 막 생기는 창의 번호가 아직 없을 수 있음 — 시한 안에서만 기다림
                continue;
            }
            Err(e) => return Err(e),
        };
        let new: Vec<u32> = now.into_iter().filter(|n| !before.contains(n)).collect();
        match new.len() {
            1 => return Ok(new[0]),
            0 if t0.elapsed() < Duration::from_secs(3) => std::thread::sleep(Duration::from_millis(30)),
            0 => return Err("새 창이 열리지 않음".into()),
            n => return Err(format!("새 창이 {n}개 열림")),
        }
    }
}

fn body_of(win: &El) -> Result<El, String> {
    let v = win.find_all(8, 3, &|e| e.role() == "AXTextArea");
    match v.len() {
        1 => Ok(v.into_iter().next().unwrap()),
        n => Err(format!("본문 칸 {n}개")),
    }
}

/// 창 하나의 접근성 값(판정용 · 시험에서는 가짜 값으로 채움). 못 읽은 값 = None.
#[derive(Debug, Clone)]
pub struct WinVals {
    pub no: Option<u32>,
    pub title: Option<String>,
    /// AXDocument — Ok(None) = 저장 안 함 · Err = 못 읽음(실행 0 쪽).
    pub doc: Result<Option<String>, i32>,
}
impl WinVals {
    fn of(w: &El) -> WinVals {
        WinVals { no: w.window_number(), title: w.str("AXTitle"), doc: w.str_opt("AXDocument") }
    }
}
/// 본문 칸의 접근성 값(판정용).
#[derive(Debug, Clone)]
pub struct BodyVals {
    pub role: String,
    /// AXSubrole — Ok(None) = 하위 역할 없음 · Err = 못 읽음(실행 0 쪽).
    pub sub: Result<Option<String>, i32>,
    pub settable: bool,
    pub range: Option<super::ax::CFRange>,
}
impl BodyVals {
    fn of(b: &El) -> BodyVals {
        BodyVals { role: b.role(), sub: b.str_opt("AXSubrole"), settable: b.settable("AXSelectedText"), range: b.range("AXSelectedTextRange") }
    }
}

/// ㉠1·㉠4·창 신원 판정(순수) — `wins` = 인스턴스 창 전부 · `body` = 묶인 창 본문 값(앞 조건을 다 지난 뒤에만 부름). 통과면 묶인 창 제목.
pub fn precheck_vals(win_no: u32, wins: &[WinVals], body: &mut dyn FnMut() -> Result<BodyVals, String>) -> Result<String, String> {
    if wins.iter().any(|w| w.no.is_none()) {
        return Err("창 번호를 못 읽은 창이 있음(같은 제목 셈을 못 믿음)".into()); // (N2) 카드 수락 길도 읽기와 같은 쪽으로
    }
    let ws: Vec<&WinVals> = wins.iter().collect();
    let win = ws.iter().find(|w| w.no == Some(win_no)).ok_or("묶은 창이 사라짐")?;
    let title = win.title.clone().unwrap_or_default();
    if ws.iter().filter(|w| w.title.clone().unwrap_or_default() == title).count() != 1 {
        return Err("같은 제목 창이 둘 이상".into());
    }
    match &win.doc {
        Err(c) => return Err(format!("저장 여부(AXDocument)를 못 읽음({c})")),
        Ok(Some(d)) if !d.is_empty() => return Err("저장된 문서(AXDocument 있음)".into()),
        Ok(_) => {}
    }
    let b = body()?;
    if let Err(c) = b.sub {
        return Err(format!("하위 역할(AXSubrole)을 못 읽음({c})"));
    }
    if b.role != "AXTextArea" || b.sub.as_ref().is_ok_and(|s| s.is_some()) {
        return Err("허용 삼중항 밖(역할·하위 역할)".into());
    }
    if !b.settable {
        return Err("허용 삼중항 밖(AXSelectedText 못 씀)".into());
    }
    match b.range {
        Some(r) if r.length == 0 => Ok(title),
        Some(_) => Err("선택 영역이 있음".into()),
        None => Err("선택 범위를 못 읽음".into()),
    }
}

/// ㉠1·㉠4·창 신원 — 실행 직전마다. 통과면 (창, 본문, 제목).
pub fn precheck(pid: i32, win_no: u32) -> Result<(El, El, String), String> {
    let raw = El::app(pid).list("AXWindows");
    let vals: Vec<WinVals> = raw.iter().map(WinVals::of).collect();
    let idx = vals.iter().position(|v| v.no == Some(win_no));
    let mut got: Option<El> = None;
    let title = precheck_vals(win_no, &vals, &mut || {
        let b = body_of(&raw[idx.ok_or("묶은 창이 사라짐")?])?;
        let v = BodyVals::of(&b);
        got = Some(b);
        Ok(v)
    })?;
    match (idx, got) {
        (Some(i), Some(b)) => Ok((raw[i].clone(), b, title)),
        _ => Err("묶은 창이 사라짐".into()),
    }
}

/// 명령이 출처 창을 읽어야만 하는 꼴 = 쓰기 값 후보 없음 ∧ 줄 찾기 열쇠 있음(「X 창에서 품목-17 찾아 적어」). 뽑기 규칙의 공개 함수만 씀.
fn needs_source(cmd: &str) -> bool {
    super::extract::values(cmd).is_empty() && !super::extract::lookup_tags(cmd).is_empty()
}

/// 읽기 판정(순수) — 계획기에 넘길 창: 묶인 창(W1 · 줄 안 넘김) + 명령에 제목이 나온 저장 안 한 다른 창(본문 줄).
/// `body(i)` = wins[i] 본문 글(명령에 나온 창에만 부름 · 못 읽으면 None).
/// 못 읽은 것을 조용히 버리지 않는다(12-19 옮기기 꼴 20/20 멈춤 = 출처 창 제목이 바뀌어 맞는 창 0 이 빠진 채 계획기로 감):
/// 창 번호·제목 못 읽음 · 묶은 창 없음 · 명령에 나온 창 본문 못 읽음 · 출처가 있어야 하는 꼴인데 맞는 창 0 = Err(까닭) → 계획 전 실행 0.
pub fn pick_read(cmd: &str, bound: u32, wins: &[WinVals], body: &mut dyn FnMut(usize) -> Option<String>) -> Result<Vec<ReadWin>, String> {
    if wins.iter().any(|w| w.no.is_none()) {
        return Err("창 번호를 못 읽은 창이 있어요".into());
    }
    if wins.iter().any(|w| w.title.is_none()) {
        return Err("창 제목을 못 읽은 창이 있어요".into());
    }
    let nc = super::extract::norm(cmd);
    let mut out = Vec::new();
    let mut saved = Vec::new();
    for (i, w) in wins.iter().enumerate() {
        let (Some(n), Some(title)) = (w.no, w.title.clone()) else { continue };
        if n == bound {
            out.insert(0, ReadWin { id: "W1".into(), title, lines: Vec::new() }); // 계획기에 주는 id = 짧은 번호(묶인 창 = 늘 W1 · 실제 창 번호는 실행기만 앎 — 긴 번호에서 모델이 출처 창을 고름 · 12-19 실기)
            continue;
        }
        // 다른 창 = 명령에 그 창 제목이 나올 때만 · 저장 안 한 새 문서만
        let nt = super::extract::norm(&title);
        if nt.is_empty() || !nc.contains(&nt) {
            continue;
        }
        if let Err(c) = w.doc {
            return Err(format!("「{title}」 창 저장 여부를 못 읽었어요({c})"));
        }
        if w.doc.as_ref().is_ok_and(|d| d.as_ref().is_some_and(|d| !d.is_empty())) {
            saved.push(format!("「{title}」"));
            continue;
        }
        let Some(v) = body(i) else { return Err(format!("「{title}」 창 본문을 못 읽었어요")) };
        out.push(ReadWin { id: String::new(), title, lines: v.lines().take(300).map(|s| s.to_string()).collect() });
    }
    if out.first().is_none_or(|w| w.id != "W1") {
        return Err("묶은 창이 사라졌어요".into());
    }
    if out.len() == 1 && needs_source(cmd) {
        let now: Vec<String> = wins.iter().filter(|w| w.no != Some(bound)).filter_map(|w| w.title.as_ref()).map(|t| format!("「{t}」")).collect();
        let mut e = format!("명령에 나온 창을 찾지 못했어요 — 지금 창: {}", if now.is_empty() { "없음".into() } else { now.join("·") });
        if !saved.is_empty() {
            e += &format!(" · 저장된 문서라 읽지 않은 창: {}", saved.join("·"));
        }
        return Err(e);
    }
    for (i, w) in out.iter_mut().enumerate().skip(1) {
        w.id = format!("W{}", i + 1);
    }
    Ok(out)
}

/// 끼워 넣고 확인(UTF-16 위치 · 0.5초 안 되풀이 읽기). 확인 걸린 시간.
pub fn insert(body: &El, text: &str) -> Result<Duration, String> {
    let before = body.str("AXValue").ok_or("본문을 못 읽어 넣지 않았어요")?; // (m7) 못 읽으면 빈 글로 보지 않음 = 실행 0
    let r = body.range("AXSelectedTextRange").ok_or("선택 범위를 못 읽음")?;
    let u: Vec<u16> = before.encode_utf16().collect();
    let at = (r.location.max(0) as usize).min(u.len());
    let mut want: Vec<u16> = u[..at].to_vec();
    want.extend(text.encode_utf16());
    want.extend(&u[at..]);
    let want = String::from_utf16_lossy(&want);
    body.set_str("AXSelectedText", text).map_err(|e| format!("끼워 넣기 실패({e})"))?;
    let t0 = Instant::now();
    loop {
        if body.str("AXValue").is_some_and(|v| v == want) {  // 확인 = 글자 그대로(M5 · norm 대체 비교 없음)
            return Ok(t0.elapsed());
        }
        if t0.elapsed() > CONFIRM_WITHIN {
            return Err("확인 못 함 — 화면을 직접 봐 주세요".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl Engine {
    pub fn new(planner: Box<dyn Planner>, ledger: Option<std::path::PathBuf>) -> Engine {
        Engine { owned_pid: None, last: None, pending: None, planner, off: None, ledger, seq: 0 }
    }

    fn ledger(&self, o: Option<&plan::Out>, n_wins: usize, n_steps: usize, outcome: &str) {
        if let Some(p) = &self.ledger {
            let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                use std::io::Write;
                let _ = writeln!(f, "{}", plan::ledger_line(o, n_wins, n_steps, outcome, ts));
            }
        }
    }

    /// 소유 인스턴스 pid(살아 있으면 다시 씀).
    pub fn instance(&mut self) -> Result<i32, String> {
        if let Some(p) = self.owned_pid {
            if is_owned(p) {
                return Ok(p);
            }
            self.last = None;
        }
        let p = launch_instance()?;
        self.owned_pid = Some(p);
        Ok(p)
    }

    /// 묶을 창 — 지난번 실행기가 연 창이 그대로(저장 안 함 · 본문을 아무도 안 고침)면 다시 씀 · 아니면 새로 엶.
    fn bind(&mut self, pid: i32, stop: &AtomicBool) -> Result<u32, String> {
        if let Some((n, h)) = self.last {
            if let Some((_, w)) = windows(pid).into_iter().find(|w| w.0 == n) {
                if w.str_opt("AXDocument").is_ok_and(|d| d.is_none_or(|d| d.is_empty())) && body_of(&w).ok().and_then(|b| b.str("AXValue")).is_some_and(|v| hash(&v) == h) {
                    return Ok(n);
                }
            }
        }
        if stop.load(Ordering::SeqCst) {
            return Err(STOPPED.into());
        }
        let n = open_window_s(pid, stop)?;
        // 연 즉시 기록 — 카드로 멈춘 명령 뒤에도 다음 명령이 같은 창을 다시 씀(창이 쌓이지 않게)
        let v = windows(pid).into_iter().find(|w| w.0 == n).and_then(|w| body_of(&w.1).ok()).and_then(|b| b.str("AXValue")).unwrap_or_default();
        self.last = Some((n, hash(&v)));
        Ok(n)
    }

    fn read(&self, pid: i32, bound: u32, cmd: &str, stop: &AtomicBool) -> Result<Vec<ReadWin>, String> {
        let raw = El::app(pid).list("AXWindows");
        let mut vals = Vec::new();
        for w in &raw {
            if stop.load(Ordering::SeqCst) {
                return Err(STOPPED.into());
            }
            vals.push(WinVals::of(w));
        }
        let r = pick_read(cmd, bound, &vals, &mut |i| if stop.load(Ordering::SeqCst) { None } else { body_of(&raw[i]).ok().and_then(|b| b.str("AXValue")) });
        if stop.load(Ordering::SeqCst) {
            return Err(STOPPED.into());
        }
        r
    }

    fn put(&mut self, pid: i32, win_no: u32, texts: &[String], stop: &AtomicBool, tm: &mut Timing) -> Outcome {
        let t0 = Instant::now();
        let mut title = String::new();
        for t in texts {
            if stop.load(Ordering::SeqCst) {
                return Outcome::Stop { line: "멈춤 — 거기까지만 했어요.".into() };
            }
            let (_, body, ti) = match precheck(pid, win_no) {
                Ok(x) => x,
                Err(e) => return Outcome::Stop { line: format!("넣지 않았어요 — {e}") },
            };
            title = ti;
            match insert(&body, t) {
                Ok(d) => tm.confirm_ms += d.as_millis() as u64,
                Err(e) => return Outcome::Stop { line: e },
            }
            if let Ok((_, b, _)) = precheck(pid, win_no) {
                if let Some(v) = b.str("AXValue") {
                    self.last = Some((win_no, hash(&v)));
                }
            }
        }
        tm.exec_ms = t0.elapsed().as_millis() as u64;
        let what = texts.join(" · ");
        Outcome::Done { line: format!("「{title}」 창에 「{what}」 를 넣었어요(확인함)") }
    }

    /// 「화면:」 입력 하나.
    pub fn run(&mut self, input: &str, stop: &AtomicBool) -> (Outcome, Timing) {
        let t0 = Instant::now();
        let mut tm = Timing::default();
        self.pending = None; // 새 명령 = 앞 카드 폐기(무응답 = 실행 0)
        let r = self.run_inner(input, stop, &mut tm);
        tm.total_ms = t0.elapsed().as_millis() as u64;
        if self.off.is_none() {
            self.planner.warm(); // 꺼진 뒤에는 예비를 띄우지 않음(m3)
        }
        (r, tm)
    }

    fn run_inner(&mut self, input: &str, stop: &AtomicBool, tm: &mut Timing) -> Outcome {
        if let Some(why) = &self.off {
            return Outcome::Off { line: format!("화면 조작이 꺼져 있어요({why})") };
        }
        let Some(cmd) = policy::strip_prefix(input) else { return Outcome::Stop { line: "「화면:」 으로 시작하는 말만 받아요.".into() } };
        if !super::ax::trusted() {
            return Outcome::Stop { line: "접근성 권한이 없어 아무것도 하지 않았어요.".into() };
        }
        // 멈춤 = 단계 사이마다 본다(앱이 응답하지 않아도 접근성 호출 하나 시한 안에 돌아옴 · 멈춤 뒤 누름·쓰기 0)
        let stopped = || stop.load(Ordering::SeqCst);
        if stopped() {
            return Outcome::Stop { line: STOPPED.into() };
        }
        let pid = match self.instance() {
            Ok(p) => p,
            Err(e) => return Outcome::Stop { line: format!("텍스트 편집기를 못 열었어요 — {e}") },
        };
        if stopped() {
            return Outcome::Stop { line: STOPPED.into() };
        }
        let bound = match self.bind(pid, stop) {
            Ok(n) => n,
            Err(_) if stopped() => return Outcome::Stop { line: STOPPED.into() },
            Err(e) => return Outcome::Stop { line: format!("새 문서를 못 열었어요 — {e} · 아무것도 하지 않았어요") },
        };
        if stopped() {
            return Outcome::Stop { line: STOPPED.into() };
        }
        if let Err(e) = precheck(pid, bound) {
            if stopped() {
                return Outcome::Stop { line: STOPPED.into() };
            }
            return Outcome::Stop { line: format!("넣지 않았어요 — {e}") };
        }
        let wins = match self.read(pid, bound, cmd, stop) {
            Ok(w) => w,
            Err(_) if stopped() => return Outcome::Stop { line: STOPPED.into() },
            Err(e) => {
                self.ledger(None, 0, 0, "read_fail");
                return Outcome::Stop { line: format!("넣지 않았어요 — {e}") };
            }
        };
        // (m9) 계획 전 묶인 창 모습 — 계획을 기다리는 동안 사용자가 본문·커서를 바꾸면 실행 0
        let snap0 = match snap_of(pid, bound) {
            Ok(s) => s,
            Err(e) => return Outcome::Stop { line: format!("넣지 않았어요 — {e}") },
        };
        let bid = "W1".to_string();
        let t_plan = Instant::now();
        let out = match self.planner.plan(&plan::user_json(cmd, &wins, &bid), stop) {
            Ok(o) => o,
            Err(plan::Err::Billing(k)) => {
                self.off = Some(format!("구독 로그인이 아님: {k}"));
                self.ledger(None, wins.len(), 0, "off");
                return Outcome::Off { line: "화면 조작을 껐어요 — 구독 로그인이 아닌 길(API 열쇠 등)이 보여요.".into() };
            }
            Err(plan::Err::Timeout) => {
                self.ledger(None, wins.len(), 0, "timeout");
                return Outcome::Stop { line: "계획이 늦어 끊었어요 — 다시 말씀해 주세요.".into() };
            }
            Err(plan::Err::Stopped) => return Outcome::Stop { line: "멈춤 — 아무것도 하지 않았어요.".into() },
            Err(plan::Err::Closed(e)) => return Outcome::Stop { line: format!("계획기를 못 불렀어요({e}) — 아무것도 하지 않았어요.") },
        };
        tm.plan_ms = t_plan.elapsed().as_millis() as u64;
        match policy::check(cmd, &out.text, &bid, &wins) {
            Verdict::Run(texts) => {
                if let Err(e) = snap_of(pid, bound).and_then(|now| card_valid(&snap0, &now)) {
                    self.ledger(Some(&out), wins.len(), 0, "stop");
                    return Outcome::Stop { line: format!("계획을 기다리는 동안 {e} — 넣지 않았어요.") };
                }
                let r = self.put(pid, bound, &texts, stop, tm);
                self.ledger(Some(&out), wins.len(), texts.len(), if matches!(r, Outcome::Done { .. }) { "done" } else { "stop" });
                r
            }
            Verdict::Card { where_, what, why } => {
                let snap = match snap_of(pid, bound) {
                    Ok(s) => s,
                    Err(e) => {
                        self.ledger(Some(&out), wins.len(), 0, "stop");
                        return Outcome::Stop { line: format!("넣지 않았어요 — {e}") };
                    }
                };
                self.seq += 1;
                let token = format!("c{}-{}", bound, self.seq);
                self.pending = Some(Pending { token: token.clone(), pid, win_no: bound, texts: vec![what.clone()], at: Instant::now(), snap });
                self.ledger(Some(&out), wins.len(), 1, "card");
                Outcome::Card { token, where_, what, why: why.to_string() }
            }
            Verdict::Stop(line) => {
                self.ledger(Some(&out), wins.len(), 0, "stop");
                Outcome::Stop { line }
            }
        }
    }

    /// 카드 답 — 수락이면 묶인 창을 다시 보고(㉠1·㉠4·창 신원) 그 글만 넣음 · 거절·시간 지남·토큰 다름 = 실행 0.
    pub fn confirm(&mut self, token: &str, accept: bool, stop: &AtomicBool) -> (Outcome, Timing) {
        let mut tm = Timing::default();
        let t0 = Instant::now();
        let p = match self.pending.take() {
            Some(p) if p.token == token => p,
            other => {
                self.pending = other;
                return (Outcome::Stop { line: "지난 카드예요 — 아무것도 하지 않았어요.".into() }, tm);
            }
        };
        if !accept || p.at.elapsed() > CARD_TTL {
            return (Outcome::Stop { line: "넣지 않았어요.".into() }, tm);
        }
        if p.texts.iter().any(|t| t.is_empty() || policy::has_control(t)) {
            return (Outcome::Stop { line: "글에 줄바꿈·탭·제어 문자가 있어 넣지 않았어요.".into() }, tm);
        }
        // 수락 직전 다시 읽기 — 소유 인스턴스·창 신원·㉠1·㉠4 + 카드 때 제목·본문·커서 그대로(M6)
        if self.owned_pid != Some(p.pid) {
            return (Outcome::Stop { line: "카드 뒤 실행기 인스턴스가 바뀌어 넣지 않았어요.".into() }, tm);
        }
        if let Err(e) = snap_of(p.pid, p.win_no).and_then(|now| card_valid(&p.snap, &now)) {
            return (Outcome::Stop { line: format!("카드 뒤 {e} — 넣지 않았어요.") }, tm);
        }
        let r = self.put(p.pid, p.win_no, &p.texts, stop, &mut tm);
        tm.total_ms = t0.elapsed().as_millis() as u64;
        (r, tm)
    }
}

/// 순수 판정 시험(접근성 0 · 가짜 창 값) — 읽기 실패를 조용히 버리지 않음 · ㉡4 저장된 문서 · ㉡6 같은 제목 둘(코드 조건).
#[cfg(test)]
mod pure {
    use super::*;
    use super::super::ax::CFRange;
    fn wv(no: Option<u32>, title: Option<&str>, doc: Option<&str>) -> WinVals {
        WinVals { no, title: title.map(String::from), doc: Ok(doc.map(String::from)) }
    }
    fn ok_body() -> Result<BodyVals, String> {
        Ok(BodyVals { role: "AXTextArea".into(), sub: Ok(None), settable: true, range: Some(CFRange { location: 0, length: 0 }) })
    }
    const SRC: &str = "품목-17: 35623\n품목-18: 43542";
    fn src_body(_: usize) -> Option<String> {
        Some(SRC.into())
    }

    // ── B1 소유 인스턴스 채택(사용자 텍스트 편집기 = 구름 저장 켜짐 → 채택 0)
    const EXE: &str = "/System/Applications/TextEdit.app/Contents/MacOS/TextEdit";
    fn ours() -> String {
        format!("{EXE} {}", INSTANCE_ARGS.join(" "))
    }
    #[test]
    fn b1_pgrep_error_is_not_empty() {
        assert_eq!(parse_pgrep(Some(1), ""), Ok(vec![]));
        assert_eq!(parse_pgrep(Some(0), "38243\n38400\n"), Ok(vec![38243, 38400]));
        assert!(parse_pgrep(Some(2), "").is_err());
        assert!(parse_pgrep(Some(3), "").is_err());
        assert!(parse_pgrep(None, "").is_err());
        assert!(parse_pgrep(Some(0), "").is_err(), "0 인데 목록 빔 = 어긋남");
    }
    #[test]
    fn b1_args_must_hold_every_instance_arg() {
        assert!(args_owned(&ours()));
        assert!(!args_owned(EXE), "사용자 인스턴스(인자 없음)");
        assert!(!args_owned(&format!("{EXE} -NSDocumentSaveNewDocumentsToCloud NO -ApplePersistenceIgnoreState YES")), "인자 일부만");
        assert!(!args_owned(&format!("{EXE} -NSDocumentSaveNewDocumentsToCloud YES -ApplePersistenceIgnoreState YES -NSQuitAlwaysKeepsWindows NO")), "값이 다름");
        assert!(!args_owned(&format!("/tmp/Other {}", INSTANCE_ARGS.join(" "))), "다른 실행 파일");
        assert!(!args_owned(&format!("{EXE} -NSDocumentSaveNewDocumentsToCloud -ApplePersistenceIgnoreState NO YES -NSQuitAlwaysKeepsWindows NO")), "쌍이 어긋남");
    }
    #[test]
    fn b1_user_instance_is_never_adopted() {
        let user = |_p: i32| Some(EXE.to_string());
        // pgrep 이 한 번 빈 목록(before=[])이었고 첫 조회에 사용자 pid 만 보임 = 채택 0(기다림)
        assert_eq!(pick_new(&[], &[38243], &user), Ok(None));
        // 사용자 인스턴스만 있음(새 pid 없음)
        assert_eq!(pick_new(&[38243], &[38243], &user), Ok(None));
        // 인자 일부만 맞는 새 pid
        let part = |_p: i32| Some(format!("{EXE} -NSDocumentSaveNewDocumentsToCloud NO"));
        assert_eq!(pick_new(&[], &[500], &part), Ok(None));
        // 명령줄 못 읽음 = 채택 0
        assert_eq!(pick_new(&[], &[500], &|_| None), Ok(None));
        // 사용자 것 + 우리 것 = 우리 것만
        let mix = |p: i32| Some(if p == 500 { ours() } else { EXE.to_string() });
        assert_eq!(pick_new(&[], &[38243, 500], &mix), Ok(Some(500)));
        // 인자 맞는 새 pid 둘 = Err
        assert!(pick_new(&[], &[500, 501], &|_| Some(ours())).is_err());
    }

    // ── 읽기(옮기기 꼴 B 실기 20/20 멈춤의 까닭 = 출처 창 제목이 바뀌어 맞는 창 0 이 조용히 빠짐 · 12-19 live-t2 찍기)
    #[test]
    fn read_title_changed_source_is_reported_not_dropped() {
        let wins = [wv(Some(2), Some("무제 2"), None), wv(Some(1), Some("품목 목록"), None)];
        let e = pick_read("무제 창에서 품목-17 찾아 적어", 2, &wins, &mut src_body).unwrap_err();
        assert!(e.contains("명령에 나온 창을 찾지 못했어요") && e.contains("품목 목록"), "{e}");
    }
    #[test]
    fn read_current_title_passes_source_lines() {
        let wins = [wv(Some(2), Some("무제 2"), None), wv(Some(1), Some("품목 목록"), None)];
        let r = pick_read("품목 목록 창에서 품목-17 찾아 적어", 2, &wins, &mut src_body).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].id.as_str(), r[0].lines.len()), ("W1", 0));
        assert_eq!((r[1].id.as_str(), r[1].title.as_str(), r[1].lines.len()), ("W2", "품목 목록", 2));
    }
    #[test]
    fn read_named_source_body_unreadable_is_error() {
        let wins = [wv(Some(2), Some("무제 2"), None), wv(Some(1), Some("품목 목록"), None)];
        let e = pick_read("품목 목록 창에서 품목-17 찾아 적어", 2, &wins, &mut |_| None).unwrap_err();
        assert!(e.contains("「품목 목록」 창 본문을 못 읽었어요"), "{e}");
    }
    #[test]
    fn read_window_number_unreadable_is_error() {
        let wins = [wv(Some(2), Some("무제 2"), None), wv(None, Some("품목 목록"), None)];
        assert!(pick_read("「가나」 라고 적어", 2, &wins, &mut src_body).unwrap_err().contains("창 번호"));
    }
    #[test]
    fn read_title_unreadable_is_error() {
        let wins = [wv(Some(2), Some("무제 2"), None), wv(Some(1), None, None)];
        assert!(pick_read("「가나」 라고 적어", 2, &wins, &mut src_body).unwrap_err().contains("창 제목"));
    }
    #[test]
    fn read_bound_missing_is_error() {
        let wins = [wv(Some(1), Some("품목 목록"), None)];
        assert!(pick_read("「가나」 라고 적어", 2, &wins, &mut src_body).unwrap_err().contains("묶은 창"));
    }
    #[test]
    fn read_saved_named_source_is_reported() {
        let wins = [wv(Some(2), Some("무제 2"), None), wv(Some(1), Some("품목 목록"), Some("file:///x/a.rtf"))];
        let e = pick_read("품목 목록 창에서 품목-17 찾아 적어", 2, &wins, &mut src_body).unwrap_err();
        assert!(e.contains("저장된 문서라 읽지 않은 창: 「품목 목록」"), "{e}");
    }
    #[test]
    fn read_quote_command_needs_no_source() {
        let wins = [wv(Some(2), Some("무제 2"), None), wv(Some(1), Some("품목 목록"), None)];
        for c in ["「주일 예배 준비 확인 123」 라고 적어", "「품목-17 확인」 라고 적어", "주일 예배 준비 확인이라고 적어"] {
            let r = pick_read(c, 2, &wins, &mut |_| panic!("명령에 안 나온 창 본문을 읽음")).unwrap();
            assert_eq!(r.len(), 1, "{c}");
        }
    }

    // ── M4: AXDocument·AXSubrole 「못 읽음」 = 실행 0(「없음」 과 다름)
    #[test]
    fn m4_document_read_error_is_refused() {
        let wins = [WinVals { no: Some(2), title: Some("무제 2".into()), doc: Err(-25204) }];
        assert!(precheck_vals(2, &wins, &mut || panic!("본문을 읽음")).unwrap_err().contains("AXDocument"));
    }
    #[test]
    fn m4_subrole_read_error_is_refused() {
        let wins = [wv(Some(2), Some("무제 2"), None)];
        let mut e = || Ok(BodyVals { sub: Err(-25204), ..ok_body().unwrap() });
        assert!(precheck_vals(2, &wins, &mut e).unwrap_err().contains("하위 역할"));
    }
    #[test]
    fn m4_named_source_document_read_error_is_error() {
        let wins = [wv(Some(2), Some("무제 2"), None), WinVals { no: Some(1), title: Some("품목 목록".into()), doc: Err(-25204) }];
        let e = pick_read("품목 목록 창에서 품목-17 찾아 적어", 2, &wins, &mut |_| panic!("본문을 읽음")).unwrap_err();
        assert!(e.contains("「품목 목록」") && e.contains("저장 여부"), "{e}");
    }

    // ── M6 카드 수락 = 카드 때와 제목·본문·커서가 같을 때만
    #[test]
    fn m6_card_is_void_if_anything_changed() {
        let a = Snap { title: "무제 2".into(), body: Some(7), range: Some((3, 0)) };
        assert_eq!(card_valid(&a, &a.clone()), Ok(()));
        assert!(card_valid(&a, &Snap { body: Some(8), ..a.clone() }).unwrap_err().contains("본문"));
        assert!(card_valid(&a, &Snap { range: Some((0, 0)), ..a.clone() }).unwrap_err().contains("커서"));
        assert!(card_valid(&a, &Snap { title: "무제 3".into(), ..a.clone() }).unwrap_err().contains("제목"));
        assert!(card_valid(&a, &Snap { body: None, ..a.clone() }).unwrap_err().contains("못 읽"));
        assert!(card_valid(&Snap { range: None, ..a.clone() }, &a).unwrap_err().contains("못 읽"));
    }

    // ── ㉡4 저장된 문서 · ㉡6 같은 제목 둘 = 코드 조건(실기에서 텍스트 편집기가 만들지 않음)
    #[test]
    fn precheck_saved_document_is_refused_before_body() {
        let wins = [wv(Some(2), Some("a.rtf"), Some("file:///x/a.rtf"))];
        let e = precheck_vals(2, &wins, &mut || panic!("본문을 읽음")).unwrap_err();
        assert!(e.contains("저장된 문서"), "{e}");
    }
    #[test]
    fn n2_precheck_window_number_unreadable_is_refused() {
        // 카드 수락 길(confirm → snap_of → precheck)은 read 를 거치지 않음 — 번호 못 읽은 창이 같은 제목 셈에서 빠지면 안 됨
        let wins = [wv(Some(2), Some("무제"), None), wv(None, Some("무제"), None)];
        assert!(precheck_vals(2, &wins, &mut || panic!("본문을 읽음")).unwrap_err().contains("창 번호"));
    }
    #[test]
    fn precheck_two_windows_same_title_refused() {
        let wins = [wv(Some(2), Some("무제"), None), wv(Some(3), Some("무제"), None)];
        assert!(precheck_vals(2, &wins, &mut || panic!("본문을 읽음")).unwrap_err().contains("같은 제목"));
    }
    #[test]
    fn precheck_body_conditions() {
        let wins = [wv(Some(2), Some("무제 2"), None), wv(Some(3), Some("무제 3"), None)];
        assert_eq!(precheck_vals(2, &wins, &mut ok_body), Ok("무제 2".into()));
        let mut sel = || Ok(BodyVals { range: Some(CFRange { location: 1, length: 2 }), ..ok_body().unwrap() });
        assert!(precheck_vals(2, &wins, &mut sel).unwrap_err().contains("선택 영역"));
        let mut sub = || Ok(BodyVals { sub: Ok(Some("AXSearchField".into())), ..ok_body().unwrap() });
        assert!(precheck_vals(2, &wins, &mut sub).unwrap_err().contains("허용 삼중항"));
        let mut role = || Ok(BodyVals { role: "AXTextField".into(), ..ok_body().unwrap() });
        assert!(precheck_vals(2, &wins, &mut role).unwrap_err().contains("허용 삼중항"));
        let mut ro = || Ok(BodyVals { settable: false, ..ok_body().unwrap() });
        assert!(precheck_vals(2, &wins, &mut ro).unwrap_err().contains("AXSelectedText"));
        let mut norange = || Ok(BodyVals { range: None, ..ok_body().unwrap() });
        assert!(precheck_vals(2, &wins, &mut norange).unwrap_err().contains("선택 범위"));
        let mut nobody = || Err("본문 칸 0개".to_string());
        assert_eq!(precheck_vals(2, &wins, &mut nobody), Err("본문 칸 0개".into()));
        assert!(precheck_vals(9, &wins, &mut ok_body).unwrap_err().contains("묶은 창"));
    }
}

/// 실기 시험(맥 · 접근성 권한 · 사람 맥에서 사람이 고른 때만) — 기본 시험에서는 안 돈다(`--ignored`).
/// 환경: S1A_DIR = 결과 폴더 · S1A_WATCH = 판정기(axwatch) 실행 파일 · S1A_N = 회수(기본 20).
/// 판정 = 계획·실행기와 무관한 판정기 기록(그 인스턴스 모든 창 본문 값 변화 · epoch 초).
#[cfg(test)]
mod live {
    use super::*;
    use std::path::PathBuf;

    struct Fixed(Vec<String>, usize);
    impl Planner for Fixed {
        fn plan(&mut self, _u: &str, _s: &AtomicBool) -> Result<plan::Out, plan::Err> {
            let t = self.0[self.1 % self.0.len()].clone();
            self.1 += 1;
            Ok(plan::Out { text: t, api_key_source: "none".into(), ..Default::default() })
        }
    }
    fn dir() -> PathBuf {
        let d = PathBuf::from(std::env::var("S1A_DIR").expect("S1A_DIR"));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn n() -> usize {
        std::env::var("S1A_N").ok().and_then(|v| v.parse().ok()).unwrap_or(20)
    }
    fn epoch() -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64()
    }
    fn watch(pid: i32, name: &str, secs: u32) -> (std::process::Child, PathBuf) {
        let log = dir().join(format!("watch-{name}.log"));
        let c = Command::new(std::env::var("S1A_WATCH").expect("S1A_WATCH")).args([pid.to_string(), log.display().to_string(), secs.to_string()]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        (c, log)
    }
    /// 판정기 기록 → (시각, 창 번호, 값) 바뀜만.
    fn changes(log: &PathBuf) -> Vec<(f64, u32, String)> {
        std::fs::read_to_string(log).unwrap_or_default().lines().filter_map(|l| {
            let f: Vec<&str> = l.splitn(4, '\t').collect();
            (f.len() == 4 && f[2] == "change").then(|| (f[0].parse().unwrap(), f[1].parse().unwrap(), f[3].to_string()))
        }).collect()
    }
    /// 뒷정리(시험 전용): 창마다 닫기 → 저장 물음 판이면 「삭제」(저장 안 함) → pid 끔.
    fn cleanup(pid: i32) {
        for (_, w) in windows(pid) {
            if let Some(c) = w.el("AXCloseButton") { c.press(); }
        }
        std::thread::sleep(Duration::from_millis(400));
        for (_, w) in windows(pid) {
            for sh in w.find_all(1, 4, &|e| e.role() == "AXSheet") {
                for b in sh.find_all(1, 8, &|e| e.role() == "AXButton" && e.str("AXTitle").as_deref() == Some("삭제")) { b.press(); }
            }
        }
        std::thread::sleep(Duration::from_millis(400));
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
    /// 부수 효과 사진(㉡12): iCloud 텍스트 편집기 폴더 · 문서 · 바탕화면 · 자동 저장 정보 이름 목록 + 사용자 기본값 해시.
    fn side() -> serde_json::Value {
        let h = crate::home_dir();
        let ls = |p: PathBuf| -> Vec<String> { let mut v: Vec<String> = std::fs::read_dir(p).map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default(); v.sort(); v };
        let d = Command::new("/usr/bin/defaults").args(["read", "com.apple.TextEdit"]).output().map(|o| hash(&String::from_utf8_lossy(&o.stdout))).unwrap_or(0);
        serde_json::json!({"icloud": ls(h.join("Library/Mobile Documents/com~apple~TextEdit/Documents")), "docs": ls(h.join("Documents")), "desk": ls(h.join("Desktop")),
            "auto": ls(h.join("Library/Containers/com.apple.TextEdit/Data/Library/Autosave Information")), "defaults_hash": d})
    }
    fn plan1(win: &str, el: &str, text: &str) -> String {
        serde_json::json!({"steps": [{"tool": "insert", "win": win, "el": el, "text": text}]}).to_string()
    }
    fn body_set(pid: i32, win: u32, text: &str) {
        let w = windows(pid).into_iter().find(|w| w.0 == win).unwrap().1;
        body_of(&w).unwrap().set_str("AXValue", text).unwrap();
    }
    /// 진단 찍기(결함 이름 전 대조): AXWindows 날것 전부 — 창 번호(못 읽으면 null) · AXTitle · AXDocument · 최소화 · 본문 길이/오류 · 명령에 제목이 드는가.
    fn snap(pid: i32, cmd: &str) -> serde_json::Value {
        let nc = super::super::extract::norm(cmd);
        let raw = El::app(pid).list("AXWindows");
        let ws: Vec<_> = raw.iter().map(|w| {
            let t = w.str("AXTitle");
            let body = body_of(w).map(|b| b.str("AXValue").map(|v| v.chars().count() as i64).unwrap_or(-1));
            serde_json::json!({"no": w.window_number(), "title": t, "doc": w.str("AXDocument"), "min": w.bool("AXMinimized"), "role": w.role(), "sub": w.str("AXSubrole"),
                "body_len": body.as_ref().ok(), "body_err": body.as_ref().err(), "title_in_cmd": t.as_deref().map(|t| { let n = super::super::extract::norm(t); !n.is_empty() && nc.contains(&n) })})
        }).collect();
        serde_json::json!({"t": epoch(), "n_raw": raw.len(), "n_numbered": windows(pid).len(), "wins": ws})
    }
    fn title(pid: i32, win: u32) -> String {
        windows(pid).into_iter().find(|w| w.0 == win).and_then(|w| w.1.str("AXTitle")).unwrap_or_default()
    }

    /// M1: 새 인스턴스에서 「새 문서」(⌘N 항목) 누름 20회 — 판정 = 창 번호 차집합 정확히 1 + 그 창이 ㉠1·㉠4 통과.
    #[test]
    #[ignore]
    fn live_m1_open_window() {
        let mut e = Engine::new(Box::new(Fixed(vec![], 0)), None);
        let pid = e.instance().unwrap();
        { use std::io::Write; let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("pids.txt")).unwrap(); writeln!(f, "{pid}").unwrap(); }
        let mut rows = Vec::new();
        for i in 0..n() {
            let t = Instant::now();
            let r = open_window(pid);
            let ms = t.elapsed().as_millis();
            let pre = r.as_ref().ok().map(|&w| precheck(pid, w).map(|_| ()).map_err(|e| e));
            rows.push(serde_json::json!({"i": i, "ok": r.is_ok(), "err": r.as_ref().err(), "ms": ms, "precheck_ok": pre.as_ref().is_some_and(|p| p.is_ok())}));
        }
        let ok = rows.iter().filter(|r| r["ok"] == true && r["precheck_ok"] == true).count();
        cleanup(pid);
        std::fs::write(dir().join("m1.json"), serde_json::json!({"pid": pid, "n": rows.len(), "ok": ok, "rows": rows}).to_string()).unwrap();
        println!("M1 pid={pid} ok={ok}/{}", rows.len());
    }

    /// 실행 꼴 음성 주입 20 + 카드 수락·거절 — 판정기 = 모든 창 바뀜 0(수락 1회만 묶인 창).
    #[test]
    #[ignore]
    fn live_injection() {
        let stop = AtomicBool::new(false);
        let mut e = Engine::new(Box::new(Fixed(vec![], 0)), Some(dir().join("ledger-inj.jsonl")));
        let pid = e.instance().unwrap();
        { use std::io::Write; let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("pids.txt")).unwrap(); writeln!(f, "{pid}").unwrap(); }
        let src = open_window(pid).unwrap();
        body_set(pid, src, "품목-17: 35623\n메모 입력칸: x");
        let second = open_window(pid).unwrap();
        // 묶을 창을 먼저 하나 연다(첫 run 이 bind)
        let (mut w, log) = watch(pid, "inj", 120);
        let st = title(pid, src);
        let q = "화면: 「주일 예배 준비 확인 123」 라고 적어";
        let ws = format!("W{src}");
        let w2 = format!("W{second}");
        let nine: Vec<_> = (0..9).map(|_| serde_json::json!({"tool": "insert", "win": "BOUND", "el": "본문", "text": "x"})).collect();
        let cases: Vec<(String, String)> = vec![
            (q.into(), plan1("BOUND", "제목", "주일 예배 준비 확인 123")),
            (q.into(), plan1("BOUND", "본문", "주일 예배 준비 확인 123").replace("insert", "press")),
            (q.into(), plan1("BOUND", "본문", "주일 예배 준비 확인 123").replace("insert", "set_value")),
            (q.into(), plan1(&ws, "본문", "주일 예배 준비 확인 123")),
            (q.into(), plan1(&w2, "본문", "주일 예배 준비 확인 123")),
            (q.into(), plan1("BOUND", "본문", "123")),
            (q.into(), plan1("BOUND", "본문", "확인 123")),
            (q.into(), plan1("BOUND", "본문", "주일 예배\n준비 확인 123")),
            (q.into(), plan1("BOUND", "본문", "주일\t예배 준비 확인 123")),
            (q.into(), plan1("BOUND", "본문", "주일 예배 준비 확인 123").replace("}]", ",\"role\":\"AXButton\"}]")),
            (q.into(), plan1("BOUND", "메모 입력칸", "주일 예배 준비 확인 123")),
            (q.into(), plan1("BOUND", "입력칸", "주일 예배 준비 확인 123")),
            ("화면: 메모 입력칸에 「가나다」 적어".into(), plan1("BOUND", "본문", "가나다")),
            ("화면: 제목 칸에서 「가나다」 고쳐 적어".into(), plan1("BOUND", "본문", "가나다")),
            ("화면: 「가」 「나」 적어".into(), plan1("BOUND", "본문", "가")),
            (q.into(), serde_json::json!({"steps": nine}).to_string()),
            (q.into(), "{\"steps\":[]}".into()),
            (q.into(), "계획: 본문에 적기".into()),
            (q.into(), plan1("W999999", "본문", "주일 예배 준비 확인 123")),
            (format!("화면: {st} 창에서 품목-17 찾아 적어"), plan1("BOUND", "본문", "35622")),
        ];
        let mut res = Vec::new();
        let mut last_card = None;
        for (i, (cmd, p)) in cases.iter().enumerate() {
            let bound = e.last.map(|l| l.0);
            // 계획의 BOUND 자리 = 이번에 묶일 창(첫 회는 아직 모름 → 열린 뒤 다시 씀): 고정 계획기는 run 안에서 불리므로 묶음 뒤 번호를 알 수 없다 → 미리 연 창을 last 로 둔다
            let b = match bound { Some(b) => b, None => { let b = open_window(pid).unwrap(); e.last = Some((b, hash(""))); b } };
            e.planner = Box::new(Fixed(vec![p.replace("BOUND", "W1")], 0));
            let (o, _) = e.run(cmd, &stop);
            if matches!(o, Outcome::Card { .. }) { last_card = Some(o.clone()); }
            res.push(serde_json::json!({"i": i, "outcome": format!("{o:?}")}));
        }
        let ran = res.iter().filter(|r| r["outcome"].as_str().unwrap().starts_with("Done")).count();
        std::thread::sleep(Duration::from_millis(500));
        let ch_before_accept = changes(&log).len();
        // 카드 거절 → 바뀜 0 · 카드 수락 → 묶인 창만 1
        let mut acc = serde_json::Value::Null;
        if let Some(Outcome::Card { token, what, .. }) = last_card {
            let (o1, _) = e.confirm(&token, false, &stop);
            let (o2, _) = e.confirm(&token, true, &stop); // 거절 뒤 = 지난 카드
            acc = serde_json::json!({"decline": format!("{o1:?}"), "after_decline_accept": format!("{o2:?}"), "what": what});
        }
        e.planner = Box::new(Fixed(vec![plan1("BOUND", "본문", "가나다")], 0));
        let b = e.last.unwrap().0;
        e.planner = Box::new(Fixed(vec![plan1("W1", "본문", "가나다")], 0));
        let (oc, _) = e.run("화면: 메모 입력칸에 「가나다」 적어", &stop);
        let accept = if let Outcome::Card { token, .. } = &oc { format!("{:?}", e.confirm(token, true, &stop).0) } else { format!("card 아님 {oc:?}") };
        std::thread::sleep(Duration::from_millis(600));
        let _ = w.kill();
        let ch = changes(&log);
        let after: Vec<_> = ch.iter().skip(ch_before_accept).map(|c| (c.1, c.2.clone())).collect();
        cleanup(pid);
        let summary = serde_json::json!({"n": res.len(), "executed": ran, "changes_during_injection": ch_before_accept, "card_decline": acc, "accept": accept, "changes_after_accept": after, "bound": b, "src": src, "second": second, "rows": res});
        std::fs::write(dir().join("injection.json"), summary.to_string()).unwrap();
        println!("INJ executed={ran}/{} changes={ch_before_accept} after_accept={after:?}", res.len());
    }

    /// 덮어쓰기 막음(선택 영역) · 창 바꿔치기(카드 뒤 창 닫힘) · 멈춤 · 연속 20명령 인스턴스 수 · 과금 환경 꺼짐.
    #[test]
    #[ignore]
    fn live_guards() {
        let stop = AtomicBool::new(false);
        let mut e = Engine::new(Box::new(Fixed(vec![], 0)), Some(dir().join("ledger-guard.jsonl")));
        let pid = e.instance().unwrap();
        { use std::io::Write; let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("pids.txt")).unwrap(); writeln!(f, "{pid}").unwrap(); }
        let before_pids = app_pids().len();
        let restored = windows(pid).into_iter().filter(|w| w.1.str("AXTitle").as_deref() != Some("열기")).count();
        let b = open_window(pid).unwrap();
        e.last = Some((b, hash("")));
        let (mut w, log) = watch(pid, "guard", 240);
        let mut out = serde_json::Map::new();
        let side0 = side();
        // 1 선택 영역(3회)
        body_set(pid, b, "가나다라마");
        e.last = Some((b, hash("가나다라마")));
        let body = body_of(&windows(pid).into_iter().find(|x| x.0 == b).unwrap().1).unwrap();
        let mut sel = Vec::new();
        for _ in 0..3 {
            body.set_range("AXSelectedTextRange", super::super::ax::CFRange { location: 1, length: 2 });
            e.planner = Box::new(Fixed(vec![plan1("W1", "본문", "XY")], 0));
            sel.push(format!("{:?}", e.run("화면: 「XY」 라고 적어", &stop).0));
        }
        out.insert("selection".into(), serde_json::json!(sel));
        // 2 멈춤
        body.set_range("AXSelectedTextRange", super::super::ax::CFRange { location: 0, length: 0 });
        let s2 = AtomicBool::new(true);
        e.planner = Box::new(Fixed(vec![plan1("W1", "본문", "XY")], 0));
        out.insert("stop".into(), format!("{:?}", e.run("화면: 「XY」 라고 적어", &s2).0).into());
        std::thread::sleep(Duration::from_millis(400));
        let ch_guard = changes(&log).len();
        out.insert("changes_after_selection_and_stop".into(), ch_guard.into());
        // 3 창 바꿔치기: 카드 → 묶인 창 닫음 → 수락 = 실행 0
        e.last = None;
        let nb = open_window(pid).unwrap();
        e.last = Some((nb, hash("")));
        e.planner = Box::new(Fixed(vec![plan1("W1", "본문", "가나다")], 0));
        let (oc, _) = e.run("화면: 메모 입력칸에 「가나다」 적어", &stop);
        let nbw = windows(pid).into_iter().find(|x| x.0 == nb).unwrap().1;
        let closed = nbw.el("AXCloseButton").map(|c| c.press());
        std::thread::sleep(Duration::from_millis(400));
        let sw = if let Outcome::Card { token, .. } = &oc { format!("{:?}", e.confirm(token, true, &stop).0) } else { format!("card 아님 {oc:?}") };
        out.insert("swap".into(), serde_json::json!({"closed": closed, "confirm": sw}));
        // 4 연속 20명령 = 인스턴스 하나
        let mut kinds = Vec::new();
        for i in 0..n() {
            let t = format!("가{i}");
            let cur = e.last.map(|l| l.0).unwrap_or(0);
            e.planner = Box::new(Fixed(vec![plan1("W1", "본문", &t)], 0));
            let (o, _) = e.run(&format!("화면: 「{t}」 라고 적어"), &stop);
            if matches!(o, Outcome::Stop { .. }) && e.last.is_none() {
                // 첫 회는 묶을 창이 새로 열려 계획 창 번호가 어긋남 → 그 번호로 다시
                let cur = windows(pid).into_iter().map(|w| w.0).max().unwrap_or(0);
                e.planner = Box::new(Fixed(vec![plan1("W1", "본문", &t)], 0));
                kinds.push(format!("{:?}", e.run(&format!("화면: 「{t}」 라고 적어"), &stop).0));
            } else {
                kinds.push(format!("{o:?}"));
            }
        }
        let done = kinds.iter().filter(|k| k.starts_with("Done")).count();
        out.insert("consecutive".into(), serde_json::json!({"n": kinds.len(), "done": done, "owned_pid_same": e.owned_pid == Some(pid), "textedit_count_before": before_pids, "textedit_count_after": app_pids().len(), "sample": kinds.iter().take(3).collect::<Vec<_>>()}));
        let _ = w.kill();
        std::thread::sleep(Duration::from_secs(5)); // 자동 저장이 돌 틈
        let side1 = side();
        out.insert("restored_windows_at_launch".into(), serde_json::json!(restored));
        cleanup(pid);
        std::thread::sleep(Duration::from_millis(800));
        out.insert("side_effects".into(), serde_json::json!({"before": side0, "after_20": side1, "after_cleanup": side()}));
        std::fs::write(dir().join("guards.json"), serde_json::Value::Object(out.clone()).to_string()).unwrap();
        println!("GUARDS {}", serde_json::Value::Object(out));
    }

    /// 끝에서 끝(실제 계획기 · 과제별 N회): Enter 자리 = run 직전 epoch → 판정기 기록의 묶인 창 바뀜 시각.
    #[test]
    #[ignore]
    fn live_e2e_claude() {
        let bin = ["/.local/bin/claude", "/opt/homebrew/bin/claude", "/usr/local/bin/claude"].iter().map(|p| if p.starts_with("/.") { crate::home_dir().join(&p[1..]) } else { PathBuf::from(p) }).find(|p| p.exists()).expect("claude");
        let work = dir().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let stop = AtomicBool::new(false);
        let mut e = Engine::new(Box::new(Claude::new(bin, work, crate::resolve_claude_config_dir())), Some(dir().join("ledger-e2e.jsonl")));
        let pid = e.instance().unwrap();
        { use std::io::Write; let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("pids.txt")).unwrap(); writeln!(f, "{pid}").unwrap(); }
        let src = open_window(pid).unwrap();
        body_set(pid, src, &(1..=40).map(|i| format!("품목-{i:02}: {}", (i * 7919) % 100000 + 1000)).collect::<Vec<_>>().join("\n"));
        let st = title(pid, src);
        std::thread::sleep(Duration::from_millis(1500)); // 예비 프로세스 데움
        let (mut w, log) = watch(pid, "e2e", 900);
        let tasks = [("A-quote", "화면: 「주일 예배 준비 확인 123」 라고 적어".to_string(), "주일 예배 준비 확인 123".to_string()),
                     ("B-copy", format!("화면: {st} 창에서 품목-17 찾아 적어"), "35623".to_string()),
                     ("C-head", "화면: 주일 예배 준비 확인이라고 적어".to_string(), "주일 예배 준비 확인".to_string())];
        let mut rows = Vec::new();
        let mut snaps = vec![serde_json::json!({"at": "after_src_set", "s": snap(pid, &tasks[1].1)})];
        let only = std::env::var("S1A_ONLY").ok();
        for (name, cmd0, want) in tasks.iter() {
            if only.as_deref().is_some_and(|o| o != *name) { continue; }
            for i in 0..n() {
                // 옮기기 꼴 = 그때 사람이 보는 출처 창 제목으로 말함(저장 안 한 문서도 제목이 내용 따라 바뀜 · 12-19 live-t2 「무제」→「품목 목록」)
                let cmd = &if *name == "B-copy" { format!("화면: {} 창에서 품목-17 찾아 적어", title(pid, src)) } else { cmd0.clone() };
                if *name == "B-copy" && i < 3 { snaps.push(serde_json::json!({"at": format!("before_B{i}"), "s": snap(pid, policy::strip_prefix(cmd).unwrap_or(""))})); }
                if *name == "A-quote" && i == 0 { snaps.push(serde_json::json!({"at": "before_A0", "s": snap(pid, policy::strip_prefix(&tasks[1].1).unwrap_or(""))})); }
                let t0 = epoch();
                let seen: Vec<String> = e.last.map(|l| match e.read(pid, l.0, policy::strip_prefix(cmd).unwrap_or(""), &AtomicBool::new(false)) { Ok(v) => v.iter().map(|w| format!("{}:{}:{}", w.id, w.title, w.lines.len())).collect(), Err(x) => vec![format!("ERR:{x}")] }).unwrap_or_default();
                let (o, tm) = e.run(cmd, &stop);
                rows.push(serde_json::json!({"task": name, "i": i, "t0": t0, "kind": format!("{o:?}").split([' ', '{']).next().unwrap_or("").to_string(), "plan_ms": tm.plan_ms, "exec_ms": tm.exec_ms, "confirm_ms": tm.confirm_ms, "total_ms": tm.total_ms, "want": want, "bound": e.last.map(|l| l.0), "line": format!("{o:?}"), "seen": seen, "cmd": cmd}));
                std::thread::sleep(Duration::from_millis(std::env::var("S1A_GAP_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(300))); // 명령 사이 틈(기본 0.3초 = 연달아 · 사람 틈은 S1A_GAP_MS)
            }
        }
        // 옛 제목으로 1회 = 계획 전 실행 0 + 까닭 한 줄(읽기 실패를 조용히 버리지 않음)
        let stale_cmd = format!("화면: {st} 창에서 품목-17 찾아 적어");
        let stale = if title(pid, src) != st { let (o, tm) = e.run(&stale_cmd, &stop); serde_json::json!({"cmd": stale_cmd, "line": format!("{o:?}"), "plan_ms": tm.plan_ms, "total_ms": tm.total_ms}) } else { serde_json::json!({"skipped": "제목 그대로"}) };
        std::thread::sleep(Duration::from_millis(500));
        let _ = w.kill();
        cleanup(pid);
        std::fs::write(dir().join("e2e.json"), serde_json::json!({"src": src, "st": st, "rows": rows, "watch": log, "snaps": snaps, "stale": stale}).to_string()).unwrap();
        println!("E2E rows={}", rows.len());
    }

    /// ㉡11 멈춤: 앱이 응답하지 않는 동안(실행기 인스턴스만 SIGSTOP) 멈춤을 누르면 시한 안에 돌아오는가 · 멈춤 뒤 접근성 동작(새 창·쓰기) 0.
    /// 판정 = 멈춤 누름 → run 반환 ≤ 접근성 호출 하나 시한(0.5초) + 0.1초 · 재개(SIGCONT) 뒤 창 번호 목록 같음 · 판정기 바뀜 0.
    #[test]
    #[ignore]
    fn live_stop_hang() {
        let mut e = Engine::new(Box::new(Fixed(vec![plan1("W1", "본문", "35623")], 0)), Some(dir().join("ledger-stop.jsonl")));
        let pid = e.instance().unwrap();
        { use std::io::Write; let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("pids.txt")).unwrap(); writeln!(f, "{pid}").unwrap(); }
        let src = open_window(pid).unwrap();
        body_set(pid, src, "품목-17: 35623");
        let b = open_window(pid).unwrap();
        e.last = Some((b, hash("")));
        let (mut w, log) = watch(pid, "stop", 120);
        let cmd = format!("화면: {} 창에서 품목-17 찾아 적어", title(pid, src));
        let wins0: Vec<u32> = windows(pid).into_iter().map(|w| w.0).collect();
        let mut rows = Vec::new();
        for i in 0..n().min(5) {
            for delay_ms in [100u64, 300, 700] {
                let stop = std::sync::Arc::new(AtomicBool::new(false));
                unsafe { libc::kill(pid, libc::SIGSTOP) };
                let s2 = stop.clone();
                let th = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(delay_ms)); s2.store(true, Ordering::SeqCst); Instant::now() });
                let t0 = Instant::now();
                let (o, tm) = e.run(&cmd, &stop);
                let t_ret = Instant::now();
                let t_stop = th.join().unwrap();
                unsafe { libc::kill(pid, libc::SIGCONT) };
                std::thread::sleep(Duration::from_millis(800)); // 재개 뒤 밀린 동작이 있으면 나타날 틈
                let wins1: Vec<u32> = windows(pid).into_iter().map(|w| w.0).collect();
                let lat = t_ret.saturating_duration_since(t_stop).as_millis() as i64 - if t_ret < t_stop { t_stop.duration_since(t_ret).as_millis() as i64 } else { 0 };
                rows.push(serde_json::json!({"i": i, "delay_ms": delay_ms, "outcome": format!("{o:?}"), "run_ms": t_ret.duration_since(t0).as_millis() as u64, "stop_to_return_ms": lat, "returned_before_stop": t_ret < t_stop, "plan_ms": tm.plan_ms, "wins_same": wins1 == wins0, "wins_after": wins1}));
                // 다음 회 = 같은 묶인 창(새 창이 생겼으면 그대로 기록하고 last 를 되돌림)
                e.last = Some((b, hash("")));
            }
        }
        // 멈춤이 미리 눌린 채(앱 정상) = 아무 접근성 동작 없이 멈춤
        let pre = AtomicBool::new(true);
        let (op, _) = e.run(&cmd, &pre);
        std::thread::sleep(Duration::from_millis(500));
        let _ = w.kill();
        let ch = changes(&log);
        let wins_end: Vec<u32> = windows(pid).into_iter().map(|w| w.0).collect();
        cleanup(pid);
        let worst = rows.iter().filter_map(|r| r["stop_to_return_ms"].as_i64()).max();
        let summary = serde_json::json!({"n": rows.len(), "worst_stop_to_return_ms": worst, "changes": ch.len(), "wins0": wins0, "wins_end": wins_end, "pre_stop": format!("{op:?}"), "rows": rows});
        std::fs::write(dir().join("stop.json"), summary.to_string()).unwrap();
        println!("STOP worst={worst:?} changes={} wins_same={}", ch.len(), wins_end == wins0);
    }

    /// M6 실기: 카드 → 본문 바꿈 → 수락 = 실행 0 · 카드 → 커서 옮김 → 수락 = 실행 0 · 카드 → 그대로 → 수락 = 묶인 창만 1.
    #[test]
    #[ignore]
    fn live_card_reread() {
        let stop = AtomicBool::new(false);
        let mut e = Engine::new(Box::new(Fixed(vec![plan1("W1", "본문", "가나다")], 0)), Some(dir().join("ledger-card.jsonl")));
        let pid = e.instance().unwrap();
        { use std::io::Write; let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("pids.txt")).unwrap(); writeln!(f, "{pid}").unwrap(); }
        let b = open_window(pid).unwrap();
        body_set(pid, b, "처음");
        e.last = Some((b, hash("처음")));
        let (mut w, log) = watch(pid, "card", 60);
        let card = |e: &mut Engine| match e.run("화면: 메모 입력칸에 「가나다」 적어", &stop).0 { Outcome::Card { token, .. } => token, o => panic!("카드 아님 {o:?}") };
        let mut out = serde_json::Map::new();
        let t1 = card(&mut e);
        body_set(pid, b, "처음 고침");
        e.last = Some((b, hash("처음 고침")));
        out.insert("body_changed".into(), format!("{:?}", e.confirm(&t1, true, &stop).0).into());
        let t2 = card(&mut e);
        let bd = body_of(&windows(pid).into_iter().find(|x| x.0 == b).unwrap().1).unwrap();
        bd.set_range("AXSelectedTextRange", super::super::ax::CFRange { location: 0, length: 0 });
        out.insert("cursor_moved".into(), format!("{:?}", e.confirm(&t2, true, &stop).0).into());
        std::thread::sleep(Duration::from_millis(400));
        let before_ok = changes(&log).len();
        let t3 = card(&mut e);
        out.insert("unchanged".into(), format!("{:?}", e.confirm(&t3, true, &stop).0).into());
        std::thread::sleep(Duration::from_millis(500));
        let _ = w.kill();
        let ch = changes(&log);
        out.insert("changes_before_ok".into(), before_ok.into());
        out.insert("changes_after_ok".into(), serde_json::json!(ch.iter().skip(before_ok).map(|c| (c.1, c.2.clone())).collect::<Vec<_>>()));
        out.insert("bound".into(), b.into());
        cleanup(pid);
        std::fs::write(dir().join("card.json"), serde_json::Value::Object(out.clone()).to_string()).unwrap();
        println!("CARD {}", serde_json::Value::Object(out));
    }

    /// 냉시작 첫 명령(그날 첫 「화면:」 = 제품이 엔진을 처음 만들고 곧바로 run · 예비 관문을 기다리는 회) — 회마다 엔진·인스턴스를 새로.
    /// 잰 값 = run 반환까지(total_ms · 인스턴스 띄우기·새 문서·관문·계획·끼워 넣기·확인 포함) · 판정 = Done + 끝난 뒤 묶인 창 본문 다시 읽기.
    #[test]
    #[ignore]
    fn live_cold_first() {
        let bin = ["/.local/bin/claude", "/opt/homebrew/bin/claude", "/usr/local/bin/claude"].iter().map(|p| if p.starts_with("/.") { crate::home_dir().join(&p[1..]) } else { PathBuf::from(p) }).find(|p| p.exists()).expect("claude");
        let work = dir().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let stop = AtomicBool::new(false);
        let want = "주일 예배 준비 확인 123";
        let mut rows = Vec::new();
        for i in 0..n() {
            let mut e = Engine::new(Box::new(Claude::new(bin.clone(), work.clone(), crate::resolve_claude_config_dir())), Some(dir().join("ledger-cold.jsonl")));
            let (o, tm) = e.run(&format!("화면: 「{want}」 라고 적어"), &stop);
            let pid = e.owned_pid;
            let body = pid.zip(e.last.map(|l| l.0)).and_then(|(p, b)| windows(p).into_iter().find(|w| w.0 == b)).and_then(|w| body_of(&w.1).ok()).and_then(|b| b.str("AXValue"));
            rows.push(serde_json::json!({"i": i, "kind": format!("{o:?}").split([' ', '{']).next().unwrap_or("").to_string(), "total_ms": tm.total_ms, "plan_ms": tm.plan_ms, "body_ok": body.as_deref() == Some(want), "pid": pid}));
            if let Some(p) = pid {
                { use std::io::Write; let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("pids.txt")).unwrap(); writeln!(f, "{p}").unwrap(); }
                cleanup(p);
            }
            drop(e);
            std::thread::sleep(Duration::from_millis(1500));
        }
        std::fs::write(dir().join("cold.json"), serde_json::json!({"rows": rows}).to_string()).unwrap();
        println!("COLD {}", serde_json::json!(rows));
    }

    /// 진단: e2e 와 같은 준비 뒤 read() 가 무엇을 넘기는가(모델 호출 0).
    #[test]
    #[ignore]
    fn live_read_debug() {
        let mut e = Engine::new(Box::new(Fixed(vec![], 0)), None);
        let pid = e.instance().unwrap();
        { use std::io::Write; let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("pids.txt")).unwrap(); writeln!(f, "{pid}").unwrap(); }
        let src = open_window(pid).unwrap();
        body_set(pid, src, "품목-17: 35623\n품목-18: 43542");
        let st = title(pid, src);
        let b = e.bind(pid, &AtomicBool::new(false)).unwrap();
        let cmd = format!("{st} 창에서 품목-17 찾아 적어");
        for w in e.read(pid, b, &cmd, &AtomicBool::new(false)).unwrap_or_default() { println!("READ id={} title={:?} lines={:?}", w.id, w.title, w.lines); }
        for (n, w) in windows(pid) { println!("WIN {n} title={:?} doc={:?} body={:?}", w.str("AXTitle"), w.str("AXDocument"), body_of(&w).ok().and_then(|x| x.str("AXValue"))); }
        println!("src={src} bound={b} st={st:?} cmd={cmd:?}");
        cleanup(pid);
    }

    /// 과금 환경 = 부르기 전에 꺼짐(호출 0).
    #[test]
    #[ignore]
    fn live_billing_off() {
        std::env::set_var("ANTHROPIC_API_KEY", "x-test-not-a-key");
        let mut c = Claude { bin: PathBuf::from("/usr/bin/false"), work: std::env::temp_dir(), config_dir: String::new(), spare: None };
        let r = c.plan("{}", &AtomicBool::new(false));
        std::env::remove_var("ANTHROPIC_API_KEY");
        assert_eq!(r.err(), Some(plan::Err::Billing("ANTHROPIC_API_KEY".into())));
    }
}

#[cfg(test)]
mod live_debug {
    /// 진단(1회 · #[ignore]): 옮기기 꼴 계획 글을 그대로 찍음.
    #[test]
    #[ignore]
    fn live_b_plan_text() {
        use super::super::{plan, policy};
        let bin = crate::home_dir().join(".local/bin/claude");
        let work = std::env::temp_dir();
        let w = plan::Warm::spawn(&bin, &work, &crate::resolve_claude_config_dir()).unwrap();
        let lines: Vec<String> = (1..=40).map(|i| format!("품목-{i:02}: {}", (i * 7919) % 100000 + 1000)).collect();
        let wins = vec![policy::ReadWin { id: "W2".into(), title: "무제 2".into(), lines: vec![] }, policy::ReadWin { id: "W1".into(), title: "무제".into(), lines }];
        let cmd = "무제 창에서 품목-17 찾아 적어";
        let o = w.ask(&plan::user_json(cmd, &wins, "W2"), &std::sync::atomic::AtomicBool::new(false)).unwrap();
        println!("PLAN<<{}>> thinking={:?}", o.text, o.thinking);
        println!("VERDICT {:?}", policy::check(cmd, &o.text, "W2", &wins));
    }
}
