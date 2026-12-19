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
/// 카드 유효 시간 — 지나면 무응답 = 실행 0.
pub const CARD_TTL: Duration = Duration::from_secs(120);
const CONFIRM_WITHIN: Duration = Duration::from_millis(500);

/// 계획기(제품 = claude -p · 시험 = 고정 계획 주입).
pub trait Planner: Send {
    fn plan(&mut self, user_json: &str, stop: &AtomicBool) -> Result<plan::Out, plan::Err>;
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
        let spare = plan::Warm::spawn(&bin, &work, &config_dir).ok();
        Claude { bin, work, config_dir, spare }
    }
}
impl Planner for Claude {
    fn plan(&mut self, user_json: &str, stop: &AtomicBool) -> Result<plan::Out, plan::Err> {
        let env: Vec<(String, String)> = std::env::vars().collect();
        if let Some(k) = plan::billing_env(&env) {
            return Err(plan::Err::Billing(k));
        }
        let w = match self.spare.take() {
            Some(mut w) if w.alive() => w,
            _ => plan::Warm::spawn(&self.bin, &self.work, &self.config_dir).map_err(|e| plan::Err::Closed(e.to_string()))?,
        };
        let r = w.ask(user_json, stop);
        self.spare = plan::Warm::spawn(&self.bin, &self.work, &self.config_dir).ok(); // 다음 명령 예비(새 대화)
        r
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
    let out = Command::new("/usr/bin/pgrep").args(["-x", APP_NAME]).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().filter_map(|s| s.parse().ok()).collect()).unwrap_or_default()
}

fn is_app(pid: i32) -> bool {
    Command::new("/bin/ps").args(["-o", "comm=", "-p", &pid.to_string()]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().ends_with(&format!("/{APP_NAME}"))).unwrap_or(false)
}

/// 창 번호 목록.
pub fn windows(pid: i32) -> Vec<(u32, El)> {
    El::app(pid).list("AXWindows").into_iter().filter_map(|w| w.window_number().map(|n| (n, w))).collect()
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
    let before = app_pids();
    let st = Command::new("/usr/bin/open").args(["-n", "-g", "-a", APP_NAME]).status().map_err(|e| e.to_string())?;
    if !st.success() {
        return Err("앱을 못 띄움".into());
    }
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(6) {
        let new: Vec<i32> = app_pids().into_iter().filter(|p| !before.contains(p)).collect();
        match new.len() {
            0 => std::thread::sleep(Duration::from_millis(50)),
            1 => {
                // 메뉴 막대가 접근성에 뜰 때까지
                while t0.elapsed() < Duration::from_secs(6) {
                    if new_doc_item(new[0]).is_ok() {
                        return Ok(new[0]);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                return Err("새 인스턴스 메뉴를 못 읽음".into());
            }
            _ => return Err("새 인스턴스가 둘 이상".into()),
        }
    }
    Err("새 인스턴스가 안 뜸".into())
}

/// 새 문서 창 열기 — 판정 = 누름 반환값이 아니라 **창 번호 차집합이 정확히 1**(0 이거나 2 이상 = 실패).
pub fn open_window(pid: i32) -> Result<u32, String> {
    let before: Vec<u32> = windows(pid).into_iter().map(|w| w.0).collect();
    let item = new_doc_item(pid)?;
    let _ = item.press();
    let t0 = Instant::now();
    loop {
        let new: Vec<u32> = windows(pid).into_iter().map(|w| w.0).filter(|n| !before.contains(n)).collect();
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

/// ㉠1·㉠4·창 신원 — 실행 직전마다. 통과면 (창, 본문, 제목).
pub fn precheck(pid: i32, win_no: u32) -> Result<(El, El, String), String> {
    let ws = windows(pid);
    let win = ws.iter().find(|w| w.0 == win_no).map(|w| w.1.clone()).ok_or("묶은 창이 사라짐")?;
    let title = win.str("AXTitle").unwrap_or_default();
    if ws.iter().filter(|w| w.1.str("AXTitle").unwrap_or_default() == title).count() != 1 {
        return Err("같은 제목 창이 둘 이상".into());
    }
    if win.str("AXDocument").is_some_and(|d| !d.is_empty()) {
        return Err("저장된 문서(AXDocument 있음)".into());
    }
    let body = body_of(&win)?;
    if body.role() != "AXTextArea" || body.str("AXSubrole").is_some() {
        return Err("허용 삼중항 밖(역할·하위 역할)".into());
    }
    if !body.settable("AXSelectedText") {
        return Err("허용 삼중항 밖(AXSelectedText 못 씀)".into());
    }
    match body.range("AXSelectedTextRange") {
        Some(r) if r.length == 0 => Ok((win, body, title)),
        Some(_) => Err("선택 영역이 있음".into()),
        None => Err("선택 범위를 못 읽음".into()),
    }
}

/// 끼워 넣고 확인(UTF-16 위치 · 0.5초 안 되풀이 읽기). 확인 걸린 시간.
pub fn insert(body: &El, text: &str) -> Result<Duration, String> {
    let before = body.str("AXValue").unwrap_or_default();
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
        if body.str("AXValue").is_some_and(|v| v == want || super::extract::norm(&v) == super::extract::norm(&want)) {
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
            if is_app(p) {
                return Ok(p);
            }
            self.last = None;
        }
        let p = launch_instance()?;
        self.owned_pid = Some(p);
        Ok(p)
    }

    /// 묶을 창 — 지난번 실행기가 연 창이 그대로(저장 안 함 · 본문을 아무도 안 고침)면 다시 씀 · 아니면 새로 엶.
    fn bind(&mut self, pid: i32) -> Result<u32, String> {
        if let Some((n, h)) = self.last {
            if let Some((_, w)) = windows(pid).into_iter().find(|w| w.0 == n) {
                if w.str("AXDocument").is_none_or(|d| d.is_empty()) && body_of(&w).ok().and_then(|b| b.str("AXValue")).is_some_and(|v| hash(&v) == h) {
                    return Ok(n);
                }
            }
        }
        let n = open_window(pid)?;
        self.last = None;
        Ok(n)
    }

    fn read(&self, pid: i32, bound: u32, cmd: &str) -> Vec<ReadWin> {
        let nc = super::extract::norm(cmd);
        let mut out = Vec::new();
        for (n, w) in windows(pid) {
            let title = w.str("AXTitle").unwrap_or_default();
            if n == bound {
                out.push(ReadWin { id: format!("W{n}"), title, lines: Vec::new() });
                continue;
            }
            // 다른 창 = 명령에 그 창 제목이 나올 때만 · 저장 안 한 새 문서만
            let nt = super::extract::norm(&title);
            if nt.is_empty() || !nc.contains(&nt) || w.str("AXDocument").is_some_and(|d| !d.is_empty()) {
                continue;
            }
            let lines = body_of(&w).ok().and_then(|b| b.str("AXValue")).map(|v| v.lines().take(300).map(|s| s.to_string()).collect()).unwrap_or_default();
            out.push(ReadWin { id: format!("W{n}"), title, lines });
        }
        out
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
        let pid = match self.instance() {
            Ok(p) => p,
            Err(e) => return Outcome::Stop { line: format!("텍스트 편집기를 못 열었어요 — {e}") },
        };
        let bound = match self.bind(pid) {
            Ok(n) => n,
            Err(e) => return Outcome::Stop { line: format!("새 문서를 못 열었어요 — {e} · 아무것도 하지 않았어요") },
        };
        if let Err(e) = precheck(pid, bound) {
            return Outcome::Stop { line: format!("넣지 않았어요 — {e}") };
        }
        let wins = self.read(pid, bound, cmd);
        let bid = format!("W{bound}");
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
                let r = self.put(pid, bound, &texts, stop, tm);
                self.ledger(Some(&out), wins.len(), texts.len(), if matches!(r, Outcome::Done { .. }) { "done" } else { "stop" });
                r
            }
            Verdict::Card { where_, what, why } => {
                self.seq += 1;
                let token = format!("c{}-{}", bound, self.seq);
                self.pending = Some(Pending { token: token.clone(), pid, win_no: bound, texts: vec![what.clone()], at: Instant::now() });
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
        let r = self.put(p.pid, p.win_no, &p.texts, stop, &mut tm);
        tm.total_ms = t0.elapsed().as_millis() as u64;
        (r, tm)
    }
}
