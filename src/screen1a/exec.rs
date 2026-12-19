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
        let spare = self.spare.take().and_then(|mut w| if w.alive() { Some(w) } else { None });
        let w = match spare {
            Some(w) => w,
            None => plan::Warm::spawn(&self.bin, &self.work, &self.config_dir).map_err(|e| plan::Err::Closed(e.to_string()))?,
        };
        w.ask(user_json, stop)
    }
    fn warm(&mut self) {
        if self.spare.is_none() {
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
    let out = crate::hidden_command("/usr/bin/pgrep").args(["-x", APP_NAME]).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().filter_map(|s| s.parse().ok()).collect()).unwrap_or_default()
}

fn is_app(pid: i32) -> bool {
    crate::hidden_command("/bin/ps").args(["-o", "comm=", "-p", &pid.to_string()]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().ends_with(&format!("/{APP_NAME}"))).unwrap_or(false)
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
    let st = crate::hidden_command("/usr/bin/open").args(["-n", "-g", "-a", APP_NAME, "--args"]).args(INSTANCE_ARGS).status().map_err(|e| e.to_string())?;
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
        // 연 즉시 기록 — 카드로 멈춘 명령 뒤에도 다음 명령이 같은 창을 다시 씀(창이 쌓이지 않게)
        let v = windows(pid).into_iter().find(|w| w.0 == n).and_then(|w| body_of(&w.1).ok()).and_then(|b| b.str("AXValue")).unwrap_or_default();
        self.last = Some((n, hash(&v)));
        Ok(n)
    }

    fn read(&self, pid: i32, bound: u32, cmd: &str) -> Vec<ReadWin> {
        let nc = super::extract::norm(cmd);
        let mut out = Vec::new();
        for (n, w) in windows(pid) {
            let title = w.str("AXTitle").unwrap_or_default();
            if n == bound {
                out.insert(0, ReadWin { id: "W1".into(), title, lines: Vec::new() }); // 계획기에 주는 id = 짧은 번호(묶인 창 = 늘 W1 · 실제 창 번호는 실행기만 앎 — 긴 번호에서 모델이 출처 창을 고름 · 12-19 실기)
                continue;
            }
            // 다른 창 = 명령에 그 창 제목이 나올 때만 · 저장 안 한 새 문서만
            let nt = super::extract::norm(&title);
            if nt.is_empty() || !nc.contains(&nt) || w.str("AXDocument").is_some_and(|d| !d.is_empty()) {
                continue;
            }
            let lines = body_of(&w).ok().and_then(|b| b.str("AXValue")).map(|v| v.lines().take(300).map(|s| s.to_string()).collect()).unwrap_or_default();
            out.push(ReadWin { id: String::new(), title, lines });
        }
        for (i, w) in out.iter_mut().enumerate().skip(1) {
            w.id = format!("W{}", i + 1);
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
        self.planner.warm();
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
        let only = std::env::var("S1A_ONLY").ok();
        for (name, cmd, want) in tasks.iter() {
            if only.as_deref().is_some_and(|o| o != *name) { continue; }
            for i in 0..n() {
                let t0 = epoch();
                let seen: Vec<String> = e.last.map(|l| e.read(pid, l.0, policy::strip_prefix(cmd).unwrap_or("")).iter().map(|w| format!("{}:{}:{}", w.id, w.title, w.lines.len())).collect()).unwrap_or_default();
                let (o, tm) = e.run(cmd, &stop);
                rows.push(serde_json::json!({"task": name, "i": i, "t0": t0, "kind": format!("{o:?}").split([' ', '{']).next().unwrap_or("").to_string(), "plan_ms": tm.plan_ms, "exec_ms": tm.exec_ms, "confirm_ms": tm.confirm_ms, "total_ms": tm.total_ms, "want": want, "bound": e.last.map(|l| l.0), "line": format!("{o:?}"), "seen": seen, "cmd": cmd}));
                std::thread::sleep(Duration::from_millis(300));
            }
        }
        std::thread::sleep(Duration::from_millis(500));
        let _ = w.kill();
        cleanup(pid);
        std::fs::write(dir().join("e2e.json"), serde_json::json!({"src": src, "rows": rows, "watch": log}).to_string()).unwrap();
        println!("E2E rows={}", rows.len());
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
        let b = e.bind(pid).unwrap();
        let cmd = format!("{st} 창에서 품목-17 찾아 적어");
        for w in e.read(pid, b, &cmd) { println!("READ id={} title={:?} lines={:?}", w.id, w.title, w.lines); }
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
