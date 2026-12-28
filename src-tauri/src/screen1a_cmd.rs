// (1.1.24 · TICKET=skydive-1a-impl-1219) 화면 조작 1a Tauri 명령 — 깃발(~/.cys/screen-1a · 맥만)이 꺼져 있으면 아무것도 하지 않는다.
// 실행기 상태는 앱 안 하나(소유 텍스트 편집기 인스턴스 · 카드 · 장부) · 멈춤은 명령마다 따로 둔 원자 깃발(실행 중에도 바로 닿음).
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// 명령 단위 멈춤판(VERIFY-IMPL-1 M2) — 명령마다 세대 번호와 제 깃발을 잠금 **전에** 올림 · 멈춤 = 그때 올라 있는 명령(도는 것·잠금 기다리는 것)만 ·
/// 뒤에 시작한 명령은 새 깃발(앞 멈춤이 새지 않음) · 뒤 명령이 앞 명령의 멈춤을 지우지 않음(전역 bool 을 false 로 되돌리던 것 걷음).
pub struct StopBoard {
    gen: AtomicU64,
    live: Mutex<Vec<(u64, Arc<AtomicBool>)>>,
}
impl StopBoard {
    pub const fn new() -> StopBoard {
        StopBoard { gen: AtomicU64::new(0), live: Mutex::new(Vec::new()) }
    }
    pub fn begin(&self) -> (u64, Arc<AtomicBool>) {
        let g = self.gen.fetch_add(1, Ordering::SeqCst) + 1;
        let f = Arc::new(AtomicBool::new(false));
        self.live.lock().unwrap_or_else(|p| p.into_inner()).push((g, f.clone()));
        (g, f)
    }
    pub fn end(&self, g: u64) {
        self.live.lock().unwrap_or_else(|p| p.into_inner()).retain(|x| x.0 != g);
    }
    pub fn stop_all(&self) {
        for (_, f) in self.live.lock().unwrap_or_else(|p| p.into_inner()).iter() {
            f.store(true, Ordering::SeqCst);
        }
    }
}
static STOPS: StopBoard = StopBoard::new();

#[cfg(target_os = "macos")]
static ENGINE: std::sync::Mutex<Option<cys::screen1a::exec::Engine>> = std::sync::Mutex::new(None);

#[cfg(target_os = "macos")]
fn outcome_json(o: cys::screen1a::exec::Outcome, tm: cys::screen1a::exec::Timing) -> Value {
    use cys::screen1a::exec::Outcome::*;
    let t = json!({"plan_ms": tm.plan_ms, "exec_ms": tm.exec_ms, "confirm_ms": tm.confirm_ms, "total_ms": tm.total_ms});
    match o {
        Done { line } => json!({"kind": "done", "line": line, "timing": t}),
        Card { token, where_, what, why } => json!({"kind": "card", "token": token, "where": where_, "what": what, "why": why, "timing": t}),
        Stop { line } => json!({"kind": "stop", "line": line, "timing": t}),
        Off { line } => json!({"kind": "off", "line": line, "timing": t}),
    }
}

#[cfg(target_os = "macos")]
fn with_engine<F: FnOnce(&mut cys::screen1a::exec::Engine) -> Value>(f: F) -> Value {
    let mut g = match ENGINE.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if g.is_none() {
        let home = cys::home_dir();
        let bin = [home.join(".local/bin/claude"), "/opt/homebrew/bin/claude".into(), "/usr/local/bin/claude".into()].into_iter().find(|p| p.is_file());
        let Some(bin) = bin else { return json!({"kind": "stop", "line": "클로드 코드를 찾지 못했어요 — 아무것도 하지 않았어요."}) };
        let base = home.join(".cys").join("screen1a");
        let work = base.join("work");
        let _ = std::fs::create_dir_all(&work);
        let planner = cys::screen1a::exec::Claude::new(bin, work, cys::resolve_claude_config_dir());
        *g = Some(cys::screen1a::exec::Engine::new(Box::new(planner), Some(base.join("ledger.jsonl"))));
    }
    f(g.as_mut().unwrap())
}

/// 깃발 조회(화면이 「화면:」 을 가로챌지 정함 · 부를 때마다 파일을 다시 봄).
#[tauri::command]
pub fn screen_1a_enabled() -> bool {
    cys::screen1a::enabled()
}

/// 「화면:」 입력 하나 — 깃발이 꺼져 있으면 off(호출 0).
#[tauri::command]
pub async fn screen_1a_run(text: String) -> Value {
    if !cys::screen1a::enabled() {
        return json!({"kind": "off", "line": "화면 조작이 꺼져 있어요."});
    }
    #[cfg(target_os = "macos")]
    {
        let (g, stop) = STOPS.begin(); // 잠금 전에 올림 — 기다리는 동안 눌린 멈춤도 닿음
        let r = tauri::async_runtime::spawn_blocking(move || with_engine(|e| {
            let (o, tm) = e.run(&text, &stop);
            outcome_json(o, tm)
        }))
        .await
        .unwrap_or_else(|_| json!({"kind": "stop", "line": "실행기가 멈췄어요 — 아무것도 하지 않았어요."}));
        STOPS.end(g);
        r
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = text;
        json!({"kind": "off", "line": "화면 조작은 맥에서만 돼요."})
    }
}

/// 확인 카드 답(수락 = Enter 한 번 · 거절·무응답 = 실행 0).
#[tauri::command]
pub async fn screen_1a_confirm(token: String, accept: bool) -> Value {
    if !cys::screen1a::enabled() {
        return json!({"kind": "off", "line": "화면 조작이 꺼져 있어요."});
    }
    #[cfg(target_os = "macos")]
    {
        let (g, stop) = STOPS.begin();
        let r = tauri::async_runtime::spawn_blocking(move || with_engine(|e| {
            let (o, tm) = e.confirm(&token, accept, &stop);
            outcome_json(o, tm)
        }))
        .await
        .unwrap_or_else(|_| json!({"kind": "stop", "line": "실행기가 멈췄어요 — 아무것도 하지 않았어요."}));
        STOPS.end(g);
        r
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (token, accept);
        json!({"kind": "off", "line": "화면 조작은 맥에서만 돼요."})
    }
}

/// 멈춤(입력칸 멈춤 단추 · 하는 중 Esc) — 그때 올라 있는 명령만 끊음(단계 사이·계획 대기 중 · 접근성 호출 하나 시한 안).
#[tauri::command]
pub fn screen_1a_stop() {
    STOPS.stop_all();
}

#[cfg(test)]
mod tests {
    use super::*;
    /// M2: 앞 명령의 멈춤이 뒤 명령에 새지 않고 · 뒤 명령이 앞 멈춤을 지우지 않음 · 기다리는 명령도 멈춤.
    #[test]
    fn stop_is_per_command_generation() {
        let b = StopBoard::new();
        let (ga, a) = b.begin(); // A 도는 중
        let (gb, bb) = b.begin(); // B 잠금 기다리는 중
        b.stop_all();
        assert!(a.load(Ordering::SeqCst) && bb.load(Ordering::SeqCst));
        let (gc, c) = b.begin(); // 멈춤 뒤에 들어온 C
        assert!(!c.load(Ordering::SeqCst), "앞 멈춤이 뒤 명령에 샘");
        assert!(a.load(Ordering::SeqCst), "뒤 명령이 앞 멈춤을 지움");
        b.end(ga);
        b.end(gb);
        b.stop_all();
        assert!(c.load(Ordering::SeqCst));
        b.end(gc);
        let (_, d) = b.begin();
        assert!(!d.load(Ordering::SeqCst));
    }
}
