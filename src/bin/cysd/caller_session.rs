//! ★1.1.24(TICKET=cysr-1124-caller-session-impl-1216) — **좌석에서 떨어져 나간 호출자** 판정.
//!
//! 【왜】 호출자 좌석 판정(`handlers::resolve_caller_surface`)은 커널 peer pid 에서 **부모 pid 를 거슬러** 좌석 pid 를
//!   찾는다. 셸 한 줄 이중 fork(`( (cys close-surface N) & )`)는 부모를 launchd(1)로 떨어뜨려 그 사슬을 끊고, 좌석은
//!   「pane 밖 익명」 이 되어 소유 검사(surface.close)·ACL 등급(send)·묘비 관문을 건너뛰었다(AUTHORITY-THREE §1 재현:
//!   이중 fork · 닫힌 좌석의 잔여 · 다른 부서 데몬 좌석이 본부 master 좌석을 닫음).
//!
//! 【판정 — 사슬이 이미 풀린 호출자에는 부르지 않는다】 순서대로 첫 일치:
//!   ① 세션 번호(getsid)가 이 데몬 좌석 pid → 그 좌석(bash 좌석의 이중 fork — 세션은 부모가 끊겨도 남는다).
//!   ② 세션 리더가 살아 있고 그 리더의 **바로 위 부모**가 좌석 pid → 그 좌석(Claude 좌석의 Bash 도구 셸은 좌석 바로 아래의
//!      새 세션이다 · 실측 2026-12-16 좌석 claude sid 5453 · 도구 zsh sid 54663 tty 없음).
//!   ③ 호출자 환경값(CYS_SURFACE_ID·CYS_SOCKET · 커널에서 읽음)이 **다른 소켓의 좌석**을 말함 → 남의 데몬 좌석.
//!   ④ 세션 리더가 살아 있음 → 바깥(setsid 부트·phoenix 하네스·사람 셸·앱 — 스스로 세션을 연 프로세스는 리더가 살아 있다).
//!   ⑤ 리더가 죽었고 환경값이 이 데몬 좌석 번호를 말함 → 그 좌석이 있으면 그 좌석 · 없으면 **닫힌 좌석의 잔여**.
//!   ⑥ 그 밖 → 바깥.
//!   세션 번호를 못 읽음(호출자가 이미 끝남 등) = `Unreadable` · 윈도우(세션 개념 없음) = `Unsupported` — 둘은 다르다.
//!
//! 【환경값은 거부 방향으로만】 ③⑤ 는 자기신고(환경값)를 쓰지만 그 결과는 **좌석으로 취급 · 거부** 뿐이다 — 어떤 값을 써도
//!   종전보다 더 열리지 않는다(위조해 봐야 자기를 좁힌다). 환경값을 지우고 스스로 setsid 하는 **고의 우회는 막지 않는다** —
//!   같은 사용자 계정 안의 사고 방지 층이지 보안 경계가 아니다(`handlers.rs` caller_is_owner 머리말과 같은 고지).
//!
//! 【기억 없음】 닫힌 좌석을 따로 기억하지 않는다(⑤ 가 환경값의 좌석 번호로 가린다) — 그래서 상한·기한·데몬 재시작 뒤
//!   빈 기억 문제가 없다. 대가: 환경값까지 지운 잔여는 바깥으로 떨어진다(종전과 같음).

use std::collections::HashMap;
use std::path::Path;

/// 판정 결과. `Seat` 은 「그 좌석이 부른 것으로 본다」.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallerClass {
    Seat(u64),
    /// ★F1(287 VERIFY) ⑤ 환경값으로만 얻은 좌석 — **좁히는 데만** 쓴다(자리마다 「종전 판정 ∧ 그 좌석 판정」).
    ///   환경값 좌석 번호는 받는 데몬과 다른 데몬의 번호일 수 있고(번호는 데몬마다 1부터) 위조도 된다.
    EnvSeat(u64),
    /// 환경값이 말하는 좌석이 이 데몬에 없다(닫힌 좌석의 잔여) — 번호는 진단용.
    DeadSeat(u64),
    /// 다른 데몬(소켓)의 좌석에서 온 호출.
    ForeignSeat,
    /// 좌석과 이어지지 않는 바깥(사람 셸·앱·setsid 부트·데몬이 띄운 도구) — 종전 「익명」 그대로.
    Outside,
    /// 세션 번호를 못 읽음(macOS·Linux 판독 실패).
    Unreadable,
    /// 이 OS 는 세션 판정을 하지 않는다(윈도우) — 모든 자리에서 종전 그대로.
    Unsupported,
}

/// 자리 A(surface.close) — 거부할 꼴인가. 좌석 꼴(`Seat`)은 거부가 아니라 소유 게이트로 넘긴다.
/// 바깥·판독 실패·윈도우 = 종전 통과.
pub(crate) fn close_denies(c: CallerClass) -> bool {
    // EnvSeat 은 거부가 아니라 그 좌석의 소유 게이트로(= 종전 익명 통과보다 좁다).
    matches!(c, CallerClass::DeadSeat(_) | CallerClass::ForeignSeat)
}

/// 좌석 환경값 두 개(옛 이름 JAVIS_·AITERM_ 포함 · `cys::env_compat` 과 같은 순서).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SeatEnv {
    pub surface: Option<String>,
    pub socket: Option<String>,
}

/// 자리 B(tombstone.set) — 묘비를 심거나 걷을 수 있는가. `class` = 호출자 꼴(조상 사슬로 풀린 좌석도 `Seat`) ·
/// `seat_role` = 그 좌석의 역할 · `target` = 묘비 대상 역할.
/// 좌석: 특권(master·cso*) 또는 **자기 역할**만 · 역할 없는 좌석 = 거부 · 닫힌 좌석의 잔여·남의 데몬 좌석·판독 실패 = 거부
/// (부활 차단을 잘못 심는 쪽이 더 해롭고, 정당 호출자는 전부 바깥이거나 master·cso 좌석이다 — 전수 = 커밋 본문) ·
/// 바깥·윈도우(Unsupported) = 종전 통과. 데몬 내부(pid 없음)는 호출자가 부르지 않는다.
pub(crate) fn tombstone_decision(
    class: CallerClass,
    seat_role: Option<&str>,
    target: &str,
    is_privileged: impl Fn(&str) -> bool,
) -> Result<(), String> {
    match class {
        CallerClass::Outside | CallerClass::Unsupported => Ok(()),
        CallerClass::Seat(_) | CallerClass::EnvSeat(_) => match seat_role {
            Some(r) if is_privileged(r) || r == target => Ok(()),
            Some(r) => Err(format!("좌석(역할 {r})은 자기 역할이 아닌 묘비({target})를 심거나 걷을 수 없다")),
            None => Err(format!("역할 없는 좌석은 묘비({target})를 심거나 걷을 수 없다")),
        },
        CallerClass::DeadSeat(n) => Err(format!("닫힌 좌석 {n} 에 남은 프로세스는 묘비를 바꿀 수 없다")),
        CallerClass::ForeignSeat => Err("다른 부서(데몬)의 좌석은 이 데몬의 묘비를 바꿀 수 없다".into()),
        CallerClass::Unreadable => Err("호출자를 확인할 수 없어 묘비를 바꾸지 않았다".into()),
    }
}

/// OS 판독기 — 순수 판정과 떼어 시험에서 주입한다.
pub(crate) trait ProcView {
    fn sid_of(&self, pid: u32) -> Option<u32>;
    fn alive(&self, pid: u32) -> bool;
    fn parent_of(&self, pid: u32) -> Option<u32>;
    /// None = 환경을 못 읽음(맥 플랫폼 바이너리는 env 를 숨긴다 · 권한) — 「키 없음」 과 다르다.
    fn env_of(&self, pid: u32) -> Option<SeatEnv>;
    /// 실행 파일 이름(경로 마지막 조각) — 못 읽음 = None.
    fn exe_name(&self, pid: u32) -> Option<String>;
}

/// ★F3·F11(287 VERIFY) 조상에 **이 데몬이 아닌 cysd** 가 있는가 — 다른 부서 데몬의 좌석(그 자손)에서 온 호출.
///   `start` 에서 위로 최대 16단 · 이 데몬 pid 를 만나면 멈춘다(이 데몬이 띄운 것은 남이 아니다) · 판독 실패 = 아님(종전).
fn under_foreign_daemon(start: u32, own_pid: u32, v: &impl ProcView) -> bool {
    let mut cur = start;
    for _ in 0..16 {
        if cur == own_pid {
            return false;
        }
        if v.exe_name(cur).is_some_and(|n| n == "cysd") {
            return true;
        }
        match v.parent_of(cur) {
            Some(p) if p > 1 && p != cur => cur = p,
            _ => return false,
        }
    }
    false
}

/// `surface:12` · `12` · ` 0012 ` → 12. 숫자 아님 = None.
pub(crate) fn parse_surface_env(v: &str) -> Option<u64> {
    let t = v.trim();
    let t = t.strip_prefix("surface:").unwrap_or(t);
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) || t.len() > 19 {
        return None;
    }
    t.parse().ok()
}

/// 환경값 소켓이 이 데몬 소켓과 같은가 — 글자 그대로 같거나 둘 다 실재해 정규화 경로가 같을 때.
fn same_socket(env_sock: &str, own: &Path) -> bool {
    let e = Path::new(env_sock.trim());
    if e == own {
        return true;
    }
    match (e.canonicalize(), own.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// 순수 판정. `seat_pid_to_id` = 이 데몬 좌석의 (좌석 pid → 좌석 번호) · `is_live_id` = 그 번호의 좌석이 지금 목록에 있는가.
pub(crate) fn classify(
    caller_pid: u32,
    seat_pid_to_id: &HashMap<u32, u64>,
    is_live_id: impl Fn(u64) -> bool,
    own_socket: &Path,
    own_pid: u32,
    v: &impl ProcView,
) -> CallerClass {
    let Some(sid) = v.sid_of(caller_pid) else {
        return CallerClass::Unreadable;
    };
    // ①
    if let Some(id) = seat_pid_to_id.get(&sid) {
        return CallerClass::Seat(*id);
    }
    let leader_alive = sid > 1 && v.alive(sid);
    // ②
    if leader_alive {
        if let Some(id) = v.parent_of(sid).and_then(|p| seat_pid_to_id.get(&p)) {
            return CallerClass::Seat(*id);
        }
    }
    // ③′(F3·F11) 실행 파일 기준 — 호출자 또는 산 세션 리더의 조상에 남의 cysd(환경값과 무관 · `CYS_SOCKET=<본부>` 꼴도 잡는다).
    if under_foreign_daemon(caller_pid, own_pid, v) || (leader_alive && under_foreign_daemon(sid, own_pid, v)) {
        return CallerClass::ForeignSeat;
    }
    let env = v.env_of(caller_pid).unwrap_or_default();
    let env_seat = env.surface.as_deref().and_then(parse_surface_env);
    // ③ — 좌석 번호와 다른 소켓을 함께 말할 때만(사람 셸이 소켓만 export 한 것은 좌석이 아니다).
    if env_seat.is_some() {
        if let Some(s) = env.socket.as_deref().filter(|s| !s.trim().is_empty()) {
            if !same_socket(s, own_socket) {
                return CallerClass::ForeignSeat;
            }
        }
    }
    // ④
    if leader_alive {
        return CallerClass::Outside;
    }
    // ⑤
    match env_seat {
        Some(id) if is_live_id(id) => CallerClass::EnvSeat(id),
        Some(id) => CallerClass::DeadSeat(id),
        None => CallerClass::Outside, // ⑥
    }
}

/// ★1.1.25(TICKET=cysr-1125-gate-impl-1223 · codex 3회차 3) **승인 창에 답할 자격**만의 좁히기(순수) — 「바깥」 으로 떨어진 부른 쪽의 환경값이
/// 이 데몬의 **산 좌석**을 말하면 그 좌석의 뒷일로 본다. 워커가 별도 세션으로 띄운 일(중간 부모는 끝나고 세션 리더는 살아 있음)은 위 [`classify`] 의
/// ④ 가 환경값을 보기 전에 바깥으로 답한다 — 닫기·송신 ACL 에서는 그것이 맞지만(setsid 부트 보존), 자격에서는 워커의 뒷일이 바깥 사람이 된다.
/// 다른 자리의 [`classify_unresolved`] 뜻은 바꾸지 않는다. 산 좌석이 아니면(닫힌 번호) 그대로 바깥이다. 다른 소켓을 말하는 환경값은 ③ 이 먼저 걸렀다.
#[cfg_attr(not(unix), allow(dead_code))] // 부르는 자리(classify_answerer)가 유닉스에서만 부른다
fn narrow_outside(c: CallerClass, caller_pid: u32, is_live_id: impl Fn(u64) -> bool, v: &impl ProcView) -> CallerClass {
    if c != CallerClass::Outside {
        return c;
    }
    match v.env_of(caller_pid).and_then(|e| e.surface).as_deref().and_then(parse_surface_env) {
        Some(id) if is_live_id(id) => CallerClass::EnvSeat(id),
        _ => c,
    }
}

/// [`classify_unresolved`] + [`narrow_outside`] — 승인 창 관문(`answer_gate`)만 부른다.
pub(crate) fn classify_answerer(daemon: &crate::state::Daemon, caller_pid: u32) -> CallerClass {
    let c = classify_unresolved(daemon, caller_pid);
    #[cfg(unix)]
    let c = narrow_outside(c, caller_pid, |id| daemon.surfaces.lock().unwrap().contains_key(&id), &OsProcView);
    c
}

/// ★1.1.24(TICKET=cysr-1124-cycle-deadlock · 설계 5-0 (3) 「못 가르는 꼴」 의 예외) ② 갈래만 — 세션 리더가 살아 있고 그 **바로 위 부모**가
/// 좌석 pid 이면 그 좌석 pid. ①(세션 = 좌석 pid)·③~⑥ 은 None(세션 번호로 댄 좌석은 에이전트를 거쳤는지 모른다 = 사람 쪽).
#[cfg_attr(not(unix), allow(dead_code))] // 부르는 자리(cycle_guarantor)가 유닉스에만 있다
pub(crate) fn leader_parent_seat_pid(caller_pid: u32, seat_pids: &HashMap<u32, u64>, v: &impl ProcView) -> Option<u32> {
    let sid = v.sid_of(caller_pid)?;
    if seat_pids.contains_key(&sid) || sid <= 1 || !v.alive(sid) {
        return None;
    }
    v.parent_of(sid).filter(|p| seat_pids.contains_key(p))
}

/// 실제 OS 판독기(macOS·Linux).
#[cfg(unix)]
pub(crate) struct OsProcView;

#[cfg(unix)]
impl ProcView for OsProcView {
    fn sid_of(&self, pid: u32) -> Option<u32> {
        // SAFETY: getsid 는 정수 인자 하나 · 부작용 없음.
        let s = unsafe { libc::getsid(pid as libc::pid_t) };
        (s > 0).then_some(s as u32)
    }
    fn alive(&self, pid: u32) -> bool {
        // SAFETY: 신호 0 = 존재 확인만.
        let r = unsafe { libc::kill(pid as libc::pid_t, 0) };
        r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    fn parent_of(&self, pid: u32) -> Option<u32> {
        #[cfg(target_os = "macos")]
        {
            crate::state::proc_brief(pid).and_then(|b| b.parent)
        }
        #[cfg(not(target_os = "macos"))]
        {
            // /proc/<pid>/stat 의 4번째 칸(괄호 속 이름에 공백이 있을 수 있어 마지막 ')' 뒤부터 센다).
            let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let rest = &s[s.rfind(')')? + 1..];
            rest.split_whitespace().nth(1)?.parse().ok().filter(|p: &u32| *p > 0)
        }
    }
    fn exe_name(&self, pid: u32) -> Option<String> {
        use sysinfo::{Pid, ProcessesToUpdate, System};
        let target = Pid::from_u32(pid);
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[target]),
            false,
            sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::OnlyIfNotSet),
        );
        let pr = sys.process(target)?;
        let from_exe = pr.exe().and_then(|e| e.file_name()).map(|n| n.to_string_lossy().into_owned());
        from_exe.or_else(|| Some(pr.name().to_string_lossy().into_owned())).filter(|n| !n.is_empty())
    }
    fn env_of(&self, pid: u32) -> Option<SeatEnv> {
        use sysinfo::{Pid, ProcessesToUpdate, System};
        let target = Pid::from_u32(pid);
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[target]),
            false,
            sysinfo::ProcessRefreshKind::nothing().with_environ(sysinfo::UpdateKind::Always),
        );
        let pr = sys.process(target)?;
        if pr.environ().is_empty() {
            return None; // 못 봤다(숨김·권한) ≠ 키 없음
        }
        let get = |keys: &[&str]| -> Option<String> {
            keys.iter().find_map(|k| {
                let prefix = format!("{k}=");
                pr.environ()
                    .iter()
                    .find_map(|kv| kv.to_string_lossy().strip_prefix(&prefix).map(String::from))
                    .filter(|v| !v.is_empty())
            })
        };
        Some(SeatEnv {
            surface: get(&["CYS_SURFACE_ID", "JAVIS_SURFACE_ID", "AITERM_SURFACE_ID"]),
            socket: get(&["CYS_SOCKET", "JAVIS_SOCKET", "AITERM_SOCKET"]),
        })
    }
}

/// 데몬 입구 — 조상 사슬로 못 푼 호출자(pid 있음)만 넣는다. 윈도우 = `Unsupported`(종전 그대로).
/// 이 OS 가 세션 판정을 하지 않으면 그 고정 답(윈도우 = `Unsupported`) · 판정하면 None.
pub(crate) fn platform_class() -> Option<CallerClass> {
    if cfg!(windows) {
        Some(CallerClass::Unsupported)
    } else {
        None
    }
}

pub(crate) fn classify_unresolved(daemon: &crate::state::Daemon, caller_pid: u32) -> CallerClass {
    if let Some(c) = platform_class() {
        let _ = (daemon, caller_pid);
        return c;
    }
    #[cfg(not(unix))]
    {
        CallerClass::Unsupported
    }
    #[cfg(unix)]
    {
        let (map, live): (HashMap<u32, u64>, std::collections::HashSet<u64>) = {
            let s = daemon.surfaces.lock().unwrap();
            (s.values().map(|x| (x.pid, x.id)).collect(), s.keys().copied().collect())
        };
        classify(caller_pid, &map, |id| live.contains(&id), &daemon.socket_path, std::process::id(), &OsProcView)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Fake {
        sid: HashMap<u32, u32>,
        alive: Vec<u32>,
        parent: HashMap<u32, u32>,
        env: HashMap<u32, Option<SeatEnv>>,
        env_reads: RefCell<u32>,
        exe: HashMap<u32, &'static str>,
    }
    impl ProcView for Fake {
        fn sid_of(&self, pid: u32) -> Option<u32> {
            self.sid.get(&pid).copied()
        }
        fn alive(&self, pid: u32) -> bool {
            self.alive.contains(&pid)
        }
        fn parent_of(&self, pid: u32) -> Option<u32> {
            self.parent.get(&pid).copied()
        }
        fn exe_name(&self, pid: u32) -> Option<String> {
            self.exe.get(&pid).map(|s| s.to_string())
        }
        fn env_of(&self, pid: u32) -> Option<SeatEnv> {
            *self.env_reads.borrow_mut() += 1;
            self.env.get(&pid).cloned().unwrap_or(Some(SeatEnv::default()))
        }
    }
    const OWN: &str = "/tmp/own.sock";
    const OWN_PID: u32 = 40;
    fn seats() -> HashMap<u32, u64> {
        HashMap::from([(500, 7), (600, 8)]) // 좌석 pid 500 = 좌석 7 · 600 = 좌석 8
    }
    fn live(id: u64) -> bool {
        id == 7 || id == 8
    }
    fn env(surface: &str, socket: &str) -> Option<SeatEnv> {
        Some(SeatEnv { surface: Some(surface.into()), socket: Some(socket.into()) })
    }
    /// ② 만 좌석 pid 를 준다 — ① 세션 = 좌석 pid · 리더 죽음 · 리더 부모가 좌석 아님 · 세션 못 읽음 = None.
    #[test]
    fn leader_parent_seat_pid_only_branch_two() {
        let mut f = Fake::default();
        // ② 호출자 900 · 세션 리더 800(산) · 800 의 부모 = 좌석 pid 500
        f.sid.insert(900, 800);
        f.alive.push(800);
        f.parent.insert(800, 500);
        assert_eq!(leader_parent_seat_pid(900, &seats(), &f), Some(500));
        // ① 세션 = 좌석 pid
        f.sid.insert(901, 500);
        f.alive.push(500);
        assert_eq!(leader_parent_seat_pid(901, &seats(), &f), None);
        // 리더 죽음
        f.sid.insert(902, 801);
        f.parent.insert(801, 500);
        assert_eq!(leader_parent_seat_pid(902, &seats(), &f), None);
        // 리더 부모가 좌석 아님
        f.sid.insert(903, 802);
        f.alive.push(802);
        f.parent.insert(802, 1);
        assert_eq!(leader_parent_seat_pid(903, &seats(), &f), None);
        // 세션 못 읽음
        assert_eq!(leader_parent_seat_pid(904, &seats(), &f), None);
    }

    fn run(f: &Fake, pid: u32) -> CallerClass {
        classify(pid, &seats(), live, Path::new(OWN), OWN_PID, f)
    }

    #[test]
    fn bash_seat_double_fork_is_that_seat() {
        // 좌석 셸(500)이 세션 리더 · 이중 fork 자식(900)은 부모 1 이지만 세션 500.
        let f = Fake { sid: HashMap::from([(900, 500)]), alive: vec![500], ..Default::default() };
        assert_eq!(run(&f, 900), CallerClass::Seat(7));
    }

    #[test]
    fn claude_tool_shell_alive_is_that_seat() {
        // 좌석 claude(500) 아래 도구 셸(700)이 새 세션 리더 · 자식(901)은 세션 700.
        let f = Fake {
            sid: HashMap::from([(901, 700)]),
            alive: vec![700, 500],
            parent: HashMap::from([(700, 500)]),
            ..Default::default()
        };
        assert_eq!(run(&f, 901), CallerClass::Seat(7));
    }

    #[test]
    fn claude_tool_shell_dead_falls_to_env_seat() {
        let f = Fake { sid: HashMap::from([(902, 701)]), env: HashMap::from([(902, env("7", OWN))]), ..Default::default() };
        assert_eq!(run(&f, 902), CallerClass::EnvSeat(7), "⑤ = 환경값 좌석(좁히는 데만)");
        let f2 = Fake { sid: HashMap::from([(902, 701)]), env: HashMap::from([(902, env("surface:8", OWN))]), ..Default::default() };
        assert_eq!(run(&f2, 902), CallerClass::EnvSeat(8), "surface: 접두도 같은 좌석");
    }

    #[test]
    fn closed_seat_leftover_is_dead_seat() {
        let f = Fake { sid: HashMap::from([(903, 555)]), env: HashMap::from([(903, env("41", OWN))]), ..Default::default() };
        assert_eq!(run(&f, 903), CallerClass::DeadSeat(41));
    }

    #[test]
    fn other_daemon_seat_is_foreign_even_with_live_leader() {
        // 부서 데몬 bash 좌석(800 · 부모 = 남의 cysd 50)이 리더 · 환경값 = 부서 소켓의 좌석 1.
        let f = Fake {
            sid: HashMap::from([(904, 800)]),
            alive: vec![800],
            parent: HashMap::from([(800, 50)]),
            env: HashMap::from([(904, env("1", "/tmp/dept.sock"))]),
            ..Default::default()
        };
        assert_eq!(run(&f, 904), CallerClass::ForeignSeat);
    }

    /// ★1.1.25(R19 · codex 3회차 3) 세션 리더가 살아 있는 뒷일(중간 부모는 끝남) — 승인 창에 답할 자격에서는 환경값이 말하는 **산 좌석**의 뒷일이다.
    /// 다른 자리의 판정(`classify`)은 그대로 바깥이다(바로 아래 시험).
    #[test]
    fn answerer_class_binds_a_detached_job_with_a_live_leader_to_its_seat() {
        let mut f = Fake::default();
        f.sid.insert(900, 899);
        f.alive = vec![899];
        f.parent.insert(899, 1);
        let env = |s: Option<&str>, k: Option<&str>| Some(SeatEnv { surface: s.map(Into::into), socket: k.map(Into::into) });
        for (surface, socket, want) in [
            (Some("surface:7"), Some(OWN), CallerClass::EnvSeat(7)),
            (Some("7"), None, CallerClass::EnvSeat(7)),
            (Some("surface:99"), Some(OWN), CallerClass::Outside), // 닫힌 번호
            (None, Some(OWN), CallerClass::Outside),
            (Some("7"), Some("/tmp/other.sock"), CallerClass::ForeignSeat),
        ] {
            f.env.insert(900, env(surface, socket));
            let c = classify(900, &HashMap::from([(70, 7)]), |id| id == 7, Path::new(OWN), OWN_PID, &f);
            assert_eq!(narrow_outside(c, 900, |id| id == 7, &f), want, "{surface:?} · {socket:?}");
            if want == CallerClass::EnvSeat(7) {
                assert_eq!(c, CallerClass::Outside, "다른 자리의 뜻이 바뀌었다");
            }
        }
        // 이미 풀린 등급은 건드리지 않는다.
        for c in [CallerClass::Seat(3), CallerClass::DeadSeat(4), CallerClass::Unreadable, CallerClass::Unsupported] {
            assert_eq!(narrow_outside(c, 900, |_| true, &f), c);
        }
    }

    #[test]
    fn setsid_boot_with_seat_env_stays_outside() {
        // 훅이 띄운 부트 python(1000)이 스스로 세션 리더 · 부모 = 훅 셸(1001, 좌석 아님) · 환경값 = 좌석 7 · 같은 소켓.
        let f = Fake {
            sid: HashMap::from([(1002, 1000)]),
            alive: vec![1000],
            parent: HashMap::from([(1000, 1001), (1001, 500)]),
            env: HashMap::from([(1002, env("7", OWN))]),
            ..Default::default()
        };
        assert_eq!(run(&f, 1002), CallerClass::Outside, "리더가 살아 있으면 환경값으로 좌석을 만들지 않는다(결함8 부트 보존)");
    }

    #[test]
    fn human_shell_and_app_stay_outside() {
        // 터미널 앱 로그인 셸(1100 · 부모 login 1099) · 환경값에 좌석 없음.
        let f = Fake {
            sid: HashMap::from([(1101, 1100)]),
            alive: vec![1100],
            parent: HashMap::from([(1100, 1099)]),
            ..Default::default()
        };
        assert_eq!(run(&f, 1101), CallerClass::Outside);
        // 소켓만 export 한 사람 셸 = 좌석 아님(③ 은 좌석 번호가 함께 있을 때만).
        let f2 = Fake {
            sid: HashMap::from([(1102, 1100)]),
            alive: vec![1100],
            env: HashMap::from([(1102, Some(SeatEnv { surface: None, socket: Some("/tmp/other.sock".into()) }))]),
            ..Default::default()
        };
        assert_eq!(run(&f2, 1102), CallerClass::Outside);
    }

    #[test]
    fn unreadable_sid_and_unreadable_env() {
        let f = Fake::default();
        assert_eq!(run(&f, 1200), CallerClass::Unreadable, "세션 번호 못 읽음");
        // 환경 못 읽음(맥 플랫폼 바이너리) + 리더 죽음 = 바깥(종전).
        let f2 = Fake { sid: HashMap::from([(1201, 1300)]), env: HashMap::from([(1201, None)]), ..Default::default() };
        assert_eq!(run(&f2, 1201), CallerClass::Outside);
    }

    #[test]
    fn env_not_read_when_session_already_decides() {
        let f = Fake { sid: HashMap::from([(900, 500)]), ..Default::default() };
        let _ = run(&f, 900);
        assert_eq!(*f.env_reads.borrow(), 0, "① 에서 끝나면 환경을 읽지 않는다(비용)");
    }

    #[test]
    fn launchd_session_is_not_a_leader() {
        // sid 1(launchd) 은 리더로 보지 않는다 → 환경값 길.
        let f = Fake { sid: HashMap::from([(1400, 1)]), alive: vec![1], env: HashMap::from([(1400, env("7", OWN))]), ..Default::default() };
        assert_eq!(run(&f, 1400), CallerClass::EnvSeat(7));
    }

    #[test]
    fn close_site_policy_keeps_old_behaviour_for_outside_unreadable_and_windows() {
        assert!(close_denies(CallerClass::DeadSeat(3)));
        assert!(close_denies(CallerClass::ForeignSeat));
        for c in [CallerClass::Outside, CallerClass::Unreadable, CallerClass::Unsupported, CallerClass::Seat(1)] {
            assert!(!close_denies(c), "{c:?} 는 거부하지 않는다(Seat 는 소유 게이트로 · 나머지는 종전 통과)");
        }
    }

    #[test]
    fn windows_is_unsupported_not_unreadable() {
        // 윈도우는 세션 개념이 없다 — 판독 실패(Unreadable)와 갈라 모든 자리에서 종전 그대로가 되게 한다(master#04b1f6c6 ⑴).
        //   이 단언은 모든 OS 에서 돈다: 윈도우 = Unsupported 고정 · 유닉스 = 판정함(None).
        assert_eq!(platform_class(), if cfg!(windows) { Some(CallerClass::Unsupported) } else { None });
        assert!(!close_denies(CallerClass::Unsupported));
    }

    #[test]
    fn tombstone_site_policy() {
        let p = |r: &str| r == "master" || r.starts_with("cso");
        let ok = |c, r: Option<&str>, t| tombstone_decision(c, r, t, p).is_ok();
        assert!(ok(CallerClass::Outside, None, "master"), "바깥(사람 셸·데몬이 띄운 phoenix) = 종전 통과");
        assert!(ok(CallerClass::Unsupported, None, "master"), "윈도우 = 종전 통과(거부로 떨어지지 않는다 · master#04b1f6c6 ⑴)");
        assert!(ok(CallerClass::Seat(1), Some("master"), "worker-3"), "master 좌석 = 남의 역할도");
        assert!(ok(CallerClass::Seat(1), Some("cso-2"), "worker-3"), "cso* 좌석 = 남의 역할도");
        assert!(ok(CallerClass::Seat(1), Some("worker-3"), "worker-3"), "자기 역할");
        assert!(!ok(CallerClass::Seat(1), Some("worker-3"), "master"), "워커 → master 묘비 거부");
        assert!(!ok(CallerClass::Seat(1), None, "worker-3"), "역할 없는 좌석 거부");
        assert!(!ok(CallerClass::DeadSeat(4), None, "x"));
        assert!(!ok(CallerClass::ForeignSeat, None, "x"));
        assert!(!ok(CallerClass::Unreadable, None, "x"), "macOS·Linux 판독 실패 = 거부(윈도우 Unsupported 와 다름)");
    }

    #[test]
    fn foreign_daemon_by_executable_even_with_same_socket_env() {
        // F3 A8b: 부서 bash 좌석(800 · 부모 = 남의 cysd 50)이 `CYS_SOCKET=<본부>` 로 부름 — 환경 소켓이 같아도 남의 데몬.
        let f = Fake {
            sid: HashMap::from([(905, 800)]),
            alive: vec![800],
            parent: HashMap::from([(905, 800), (800, 50)]),
            exe: HashMap::from([(50, "cysd")]),
            env: HashMap::from([(905, env("1", OWN))]),
            ..Default::default()
        };
        assert_eq!(run(&f, 905), CallerClass::ForeignSeat);
        // F11: 환경값을 다 지운 부서 좌석도 같다.
        let f2 = Fake { env: HashMap::from([(905, Some(SeatEnv::default()))]), ..f };
        assert_eq!(run(&f2, 905), CallerClass::ForeignSeat);
        // 이 데몬(40)이 띄운 프로세스(phoenix 등)는 남이 아니다 — 위로 가다 이 데몬에서 멈춘다.
        let f3 = Fake {
            sid: HashMap::from([(906, 906)]),
            alive: vec![906],
            parent: HashMap::from([(906, OWN_PID), (OWN_PID, 50)]),
            exe: HashMap::from([(OWN_PID, "cysd"), (50, "cysd")]),
            ..Default::default()
        };
        assert_eq!(run(&f3, 906), CallerClass::Outside);
    }

    #[test]
    fn env_seat_only_narrows_at_every_site() {
        // 머리말 약속 「환경값은 거부 방향으로만」 — EnvSeat 의 허용 집합 ⊆ 종전(Outside) 의 허용 집합(자리마다).
        let p = |r: &str| r == "master" || r.starts_with("cso");
        for (role, target) in [(Some("master"), "worker-1"), (Some("worker-1"), "master"), (None, "x"), (Some("cso"), "y")] {
            let env_ok = tombstone_decision(CallerClass::EnvSeat(7), role, target, p).is_ok();
            let old_ok = tombstone_decision(CallerClass::Outside, None, target, p).is_ok();
            assert!(!env_ok || old_ok, "묘비: EnvSeat 이 종전보다 넓다 {role:?}→{target}");
        }
        // 닫기: EnvSeat 은 거부가 아니라 그 좌석 소유 게이트(종전 = 전부 통과) — 넓어질 수 없다.
        assert!(!close_denies(CallerClass::EnvSeat(7)));
        // send(A′)·cys-dept(C) 는 자리 코드가 「종전 판정 ∧ 좌석 판정」 · 「cso 면 종전 판정으로 내려감」 = e2e(c2_env_seat_*)·단위(identify) 로 확인.
    }

    #[test]
    fn parse_surface_env_forms() {
        assert_eq!(parse_surface_env("12"), Some(12));
        assert_eq!(parse_surface_env(" surface:0012 "), Some(12));
        assert_eq!(parse_surface_env("surface:"), None);
        assert_eq!(parse_surface_env("x1"), None);
        assert_eq!(parse_surface_env("99999999999999999999"), None);
    }

    #[cfg(unix)]
    #[test]
    fn os_view_reads_own_process() {
        let me = std::process::id();
        let v = OsProcView;
        assert!(v.sid_of(me).is_some());
        assert!(v.alive(me));
        assert!(v.parent_of(me).is_some());
        assert!(!v.alive(0x7fff_fff0), "없는 pid");
        assert_eq!(v.sid_of(0x7fff_fff0), None);
    }
}
