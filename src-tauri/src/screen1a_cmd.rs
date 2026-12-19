// (1.1.24 · TICKET=skydive-1a-impl-1219) 화면 조작 1a Tauri 명령 — 깃발(~/.cys/screen-1a · 맥만)이 꺼져 있으면 아무것도 하지 않는다.
// 실행기 상태는 앱 안 하나(소유 텍스트 편집기 인스턴스 · 카드 · 장부) · 멈춤은 따로 둔 원자 깃발(실행 중에도 바로 닿음).
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);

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
    STOP.store(false, Ordering::SeqCst);
    #[cfg(target_os = "macos")]
    {
        tauri::async_runtime::spawn_blocking(move || with_engine(|e| {
            let (o, tm) = e.run(&text, &STOP);
            outcome_json(o, tm)
        }))
        .await
        .unwrap_or_else(|_| json!({"kind": "stop", "line": "실행기가 멈췄어요 — 아무것도 하지 않았어요."}))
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
    STOP.store(false, Ordering::SeqCst);
    #[cfg(target_os = "macos")]
    {
        tauri::async_runtime::spawn_blocking(move || with_engine(|e| {
            let (o, tm) = e.confirm(&token, accept, &STOP);
            outcome_json(o, tm)
        }))
        .await
        .unwrap_or_else(|_| json!({"kind": "stop", "line": "실행기가 멈췄어요 — 아무것도 하지 않았어요."}))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (token, accept);
        json!({"kind": "off", "line": "화면 조작은 맥에서만 돼요."})
    }
}

/// 멈춤 — 다음 걸음 앞·계획 대기 중에 끊음.
#[tauri::command]
pub fn screen_1a_stop() {
    STOP.store(true, Ordering::SeqCst);
}
