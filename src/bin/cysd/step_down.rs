//! w20-cysr-44-1231 · 파이프 주인만 자기 셈을 보고 물러난다.
//! JSON 한 개씩 교체한다. version은 요청자의 제품 판, written_ms는 Unix 밀리초,
//! nonce는 128비트 소문자 hex. 답을 읽는 쪽도 반드시 nonce를 맞춘다.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const POLL: Duration = Duration::from_secs(5);
const WINDOW: u8 = 9;
const TTL: Duration = Duration::from_secs(600);
const LIMIT: usize = 1024;
const ASK: &str = "step-down.ask";
const ANSWER: &str = "step-down.answer";

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Ask {
    version: String,
    nonce: String,
    written_ms: u64,
    writer: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Healthy,
    Full,
    Leaving,
}

#[derive(Serialize)]
struct Answer<'a> {
    nonce: &'a str,
    pid: u32,
    status: Status,
    idle: usize,
    heartbeat: u64,
}

fn millis(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis()
        .try_into()
        .ok()
}

fn read_ask(file: std::fs::File) -> Option<Ask> {
    let mut bytes = Vec::new();
    file.take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > LIMIT {
        return None;
    }
    let ask: Ask = serde_json::from_slice(&bytes).ok()?;
    if !matches!(ask.writer.as_str(), "installer" | "app" | "cysd")
        || ask.version.split('.').count() != 3
        || !ask
            .version
            .split('.')
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        || ask.nonce.len() != 32
        || !ask
            .nonce
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return None;
    }
    Some(ask)
}

fn load(dir: &Path, started: SystemTime, private: impl Fn(&Path, bool) -> bool) -> Option<Ask> {
    let path = dir.join(ASK);
    if !private(dir, true) || !private(&path, false) {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let modified = file.metadata().ok()?.modified().ok()?;
    if modified <= started || modified > SystemTime::now() {
        return None;
    }
    read_ask(file)
}

fn publish(path: &Path, value: &impl Serialize) -> bool {
    let Ok(bytes) = serde_json::to_vec(value) else {
        return false;
    };
    bytes.len() <= LIMIT && cys::atomic_write_bytes(path, &bytes).is_ok()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Sample {
    heartbeat: u64,
    idle: usize,
    // 두 눈금 사이에 잠깐이라도 새 대기가 생기면 0의 연속이 끊긴다.
    openings: u64,
}

struct Seen {
    first: Instant,
    answered: bool,
}

struct Ticks {
    started: u64,
    wall: u64,
    last: Instant,
    sample: Sample,
    stalled: u8,
    empty: u8,
    seen: HashMap<String, Seen>,
}

impl Ticks {
    fn new(started: u64, now: Instant, wall: u64, sample: Sample) -> Self {
        Self {
            started,
            wall,
            last: now,
            sample,
            stalled: 0,
            empty: 0,
            seen: HashMap::new(),
        }
    }

    fn wake(&mut self, now: Instant, wall: u64, sample: Sample) {
        // 잠자기·긴 지연·시계 역행은 증거를 버리는 쪽으로만 쓴다. 밀린 눈금 보충 금지.
        let regular = (POLL..POLL * 2).contains(&now.duration_since(self.last))
            && matches!(wall.checked_sub(self.wall), Some(4000..=9999));
        // 셈 태스크가 늦어도 accept가 돌고 있으면 살아 있는 증거다.
        self.stalled = if regular && sample == self.sample {
            self.stalled.saturating_add(1)
        } else {
            0
        };
        // 초기화가 길어져도 첫 리스너보다 보충 리스너가 먼저 요청을 받지 않는다.
        self.empty = if regular
            && sample.openings != 0
            && self.sample.idle == 0
            && sample.idle == 0
            && sample.openings == self.sample.openings
        {
            self.empty.saturating_add(1)
        } else {
            0
        };
        self.last = now;
        self.wall = wall;
        self.sample = sample;
    }

    fn observe(&mut self, ask: &Ask, now: Instant) {
        // 답한 nonce를 밀어내지 않는다. 가득 차면 새 부탁을 받지 않는다.
        if self.seen.len() < 65_536 {
            self.seen.entry(ask.nonce.clone()).or_insert(Seen {
                first: now,
                answered: ask.written_ms > self.wall,
            });
        }
    }
}

/// None이면 무시하거나 다음 눈금까지 보류한다. 아직 45초를 못 채운 정체에
/// healthy로 먼저 답하면 그 한 번뿐인 부탁으로는 멈춤을 확인할 수 없다.
fn judge_ask(ask: &Ask, now: Instant, ticks: &Ticks) -> Option<Status> {
    let seen = ticks.seen.get(&ask.nonce)?;
    if seen.answered
        || ask.written_ms <= ticks.started
        || ask.written_ms > ticks.wall
        || now.checked_duration_since(seen.first)? >= TTL
    {
        return None;
    }
    if ticks.stalled >= WINDOW {
        return Some(Status::Leaving);
    }
    if ticks.sample.idle > 0 && ticks.stalled == 0 {
        Some(Status::Healthy)
    } else if ticks.empty >= WINDOW && ticks.stalled < 2 {
        Some(Status::Full)
    } else {
        None
    }
}

fn still_stalled(ticks: &Ticks, sample: Sample, now: Instant) -> bool {
    now.duration_since(ticks.last) < POLL && sample == ticks.sample
}

fn finish(
    wait: impl FnOnce(Duration) -> Result<(), std::sync::mpsc::RecvTimeoutError>,
    exit: impl FnOnce(),
) {
    let _ = wait(Duration::from_secs(5));
    exit();
}

#[cfg(windows)]
pub(super) use windows::{connect, request, start};

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::state::Daemon;
    use std::os::windows::fs::MetadataExt;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
    use std::sync::Arc;
    use tokio::net::windows::named_pipe::NamedPipeServer;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

    static HEARTBEAT: AtomicU64 = AtomicU64::new(0);
    static IDLE: AtomicUsize = AtomicUsize::new(0);
    static OPENINGS: AtomicU64 = AtomicU64::new(0);
    static REFILL: AtomicBool = AtomicBool::new(false);

    fn sample() -> Sample {
        Sample {
            heartbeat: HEARTBEAT.load(SeqCst),
            idle: IDLE.load(SeqCst),
            openings: OPENINGS.load(SeqCst),
        }
    }

    pub(crate) async fn connect(server: &NamedPipeServer) -> std::io::Result<()> {
        struct Waiting;
        impl Drop for Waiting {
            fn drop(&mut self) {
                IDLE.fetch_sub(1, SeqCst);
            }
        }
        OPENINGS.fetch_add(1, SeqCst);
        IDLE.fetch_add(1, SeqCst);
        let _waiting = Waiting;
        server.connect().await
    }

    // state_dir은 LOCALAPPDATA 아래이나 상속 권한이 보장되지 않는다. 기존 윈도우
    // check_private_file은 폴더에도 같은 소유자·DACL 검사(나/소유자 권한,
    // SYSTEM, Administrators만 허용)를 한다. ACL 변경·상대경로 폴백은 하지 않는다.
    fn private(path: &Path, dir: bool) -> bool {
        path.is_absolute()
            && std::fs::symlink_metadata(path).is_ok_and(|m| {
                m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                    && if dir { m.is_dir() } else { m.is_file() }
            })
            && cys::update::check_private_file(path).is_ok()
    }

    pub(crate) fn request(dir: &Path) {
        if !private(dir, true) {
            return;
        }
        let (Ok(nonce), Some(written_ms)) = (
            cys::update::buildinfo::random_hex128(),
            millis(SystemTime::now()),
        ) else {
            return;
        };
        let ask = Ask {
            version: env!("CARGO_PKG_VERSION").into(),
            nonce,
            written_ms,
            writer: "cysd".into(),
        };
        publish(&dir.join(ASK), &ask);
    }

    pub(crate) fn start(daemon: Arc<Daemon>, started: SystemTime) {
        let pipe = daemon.socket_path.to_string_lossy().into_owned();
        let owner = daemon.clone();
        tokio::spawn(async move {
            let mut spare: Option<tokio::task::JoinHandle<()>> = None;
            loop {
                HEARTBEAT.fetch_add(1, SeqCst);
                if REFILL.swap(false, SeqCst)
                    && IDLE.load(SeqCst) == 0
                    && spare.as_ref().is_none_or(|task| task.is_finished())
                {
                    // 재생성이 막혀도 셈은 계속 간다. 추가 리스너는 최대 하나다.
                    let (d, name) = (owner.clone(), pipe.clone());
                    spare = Some(tokio::spawn(async move {
                        let server = crate::recreate_pipe_instance(&name).await;
                        crate::pipe_listener(d, name, server).await;
                    }));
                }
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });
        let _ = std::thread::Builder::new()
            .name("cysd-step-down".into())
            .spawn(move || watch(daemon, started));
    }

    fn watch(daemon: Arc<Daemon>, started: SystemTime) {
        let dir = crate::state::state_dir(&daemon.socket_path);
        let (Some(boot), Some(wall)) = (millis(started), millis(SystemTime::now())) else {
            return;
        };
        let mut ticks = Ticks::new(boot, Instant::now(), wall, sample());
        loop {
            std::thread::sleep(POLL);
            let ask = load(&dir, started, private);
            let Some(wall) = millis(SystemTime::now()) else {
                continue;
            };
            let now = Instant::now();
            ticks.wake(now, wall, sample());
            let Some(ask) = ask else { continue };
            ticks.observe(&ask, now);
            let Some(status) = judge_ask(&ask, now, &ticks) else {
                continue;
            };
            let answer = Answer {
                nonce: &ask.nonce,
                pid: std::process::id(),
                status,
                idle: ticks.sample.idle,
                heartbeat: ticks.sample.heartbeat,
            };
            // 동기 파일 읽기는 leaving을 쓰기 전에 마친다. 그 뒤에는 정리를 기다리는
            // 5초 외에 디스크나 데몬 잠금에 매달리지 않는다.
            if status == Status::Leaving
                && (load(&dir, started, private).as_ref() != Some(&ask)
                    || judge_ask(&ask, Instant::now(), &ticks) != Some(Status::Leaving)
                    || !still_stalled(&ticks, sample(), Instant::now()))
            {
                continue;
            }
            if !publish(&dir.join(ANSWER), &answer) {
                continue;
            }
            if let Some(seen) = ticks.seen.get_mut(&ask.nonce) {
                seen.answered = true;
            }
            match status {
                Status::Healthy => {}
                Status::Full => REFILL.store(true, SeqCst),
                Status::Leaving => {
                    // 파일 쓰기 중 회복·절전이면 이미 답했어도 종료 금지.
                    if !still_stalled(&ticks, sample(), Instant::now()) {
                        continue;
                    }
                    let (done, rx) = std::sync::mpsc::channel();
                    let _ = std::thread::Builder::new().spawn(move || {
                        crate::shutdown_cleanup(&daemon, "step_down");
                        let _ = done.send(());
                    });
                    finish(|limit| rx.recv_timeout(limit), || std::process::exit(0));
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture(idle: usize) -> (Ask, Ticks) {
        let ask = Ask {
            version: "1.1.32".into(),
            nonce: "a".repeat(32),
            written_ms: 2_000,
            writer: "cysd".into(),
        };
        let sample = Sample {
            heartbeat: 1,
            idle,
            openings: 8,
        };
        let now = Instant::now();
        let mut ticks = Ticks::new(1_000, now, 3_000, sample);
        ticks.observe(&ask, now);
        (ask, ticks)
    }

    fn advance(ticks: &mut Ticks, beats: u64) {
        let mut sample = ticks.sample;
        sample.heartbeat += beats;
        ticks.wake(ticks.last + POLL, ticks.wall + 5_000, sample);
    }

    // 셈이 한 번이라도 오르면 직전 여덟 눈금의 정체는 끝난다.
    #[test]
    fn cysr_1131_44_healthy() {
        let (ask, mut ticks) = fixture(1);
        for _ in 0..8 {
            advance(&mut ticks, 0);
        }
        advance(&mut ticks, 1);
        assert_eq!(judge_ask(&ask, ticks.last, &ticks), Some(Status::Healthy));
    }

    // 대기가 아홉 눈금 내내 없을 때만 보충한다. 중간에 열렸다 닫힌 것도 센다.
    #[test]
    fn cysr_1131_44_full() {
        let (ask, mut ticks) = fixture(0);
        for i in 1_u64..=8 {
            advance(&mut ticks, (i + 1) % 2);
            assert_eq!(judge_ask(&ask, ticks.last, &ticks), None);
        }
        advance(&mut ticks, 0);
        assert_eq!(judge_ask(&ask, ticks.last, &ticks), Some(Status::Full));
        let mut sample = ticks.sample;
        sample.openings += 1;
        sample.heartbeat += 1;
        ticks.wake(ticks.last + POLL, ticks.wall + 5_000, sample);
        assert_eq!(judge_ask(&ask, ticks.last, &ticks), None);
    }

    // 첫 대기를 시작하기 전의 0은 풀이 꽉 찼다는 근거가 아니다.
    #[test]
    fn cysr_1131_44_booting() {
        let (ask, mut ticks) = fixture(0);
        ticks.sample.openings = 0;
        for _ in 0..10 {
            advance(&mut ticks, 1);
        }
        assert_eq!(judge_ask(&ask, ticks.last, &ticks), None);
    }

    // 한 번뿐인 부탁에 성급히 답하면 아홉 번째 눈금에 떠날 수 없다.
    #[test]
    fn cysr_1131_44_nine_wakes() {
        for idle in [0, 8] {
            let (ask, mut ticks) = fixture(idle);
            for _ in 0..8 {
                advance(&mut ticks, 0);
                assert_eq!(judge_ask(&ask, ticks.last, &ticks), None);
            }
            advance(&mut ticks, 0);
            assert_eq!(judge_ask(&ask, ticks.last, &ticks), Some(Status::Leaving));
        }
    }

    // 다른 nonce가 끼어도 답한 nonce와 처음 본 시각을 잊으면 안 된다.
    #[test]
    fn cysr_1131_44_replay_and_expiry() {
        let (mut ask, mut ticks) = fixture(1);
        ticks.seen.get_mut(&ask.nonce).unwrap().answered = true;
        let original = ask.nonce.clone();
        ask.nonce = "b".repeat(32);
        let first = ticks.last;
        ticks.observe(&ask, first);
        for _ in 0..9 {
            advance(&mut ticks, 0);
        }
        ticks.observe(&ask, ticks.last);
        assert_eq!(
            judge_ask(&ask, first + TTL - POLL, &ticks),
            Some(Status::Leaving)
        );
        assert_eq!(judge_ask(&ask, first + TTL, &ticks), None);
        ask.nonce = original;
        ticks.observe(&ask, ticks.last);
        assert_eq!(judge_ask(&ask, ticks.last, &ticks), None);
    }

    // 앞 데몬 몫·기동과 같은 때·미래 시각은 멈춤이 확실해도 효력이 없다.
    #[test]
    fn cysr_1131_44_before_start() {
        let (mut ask, mut ticks) = fixture(1);
        for _ in 0..9 {
            advance(&mut ticks, 0);
        }
        for time in [ticks.started - 1, ticks.started, ticks.wall + 1] {
            ask.written_ms = time;
            assert_eq!(judge_ask(&ask, ticks.last, &ticks), None);
        }
    }

    // 여덟 번 뒤 잠들거나 벽시계가 돌아가면 아홉 번째로 세지 않는다.
    #[test]
    fn cysr_1131_44_resume_and_rollback() {
        for gap in [Some(90_000_u64), None] {
            let (ask, mut ticks) = fixture(2);
            for _ in 0..8 {
                advance(&mut ticks, 0);
            }
            let wall = gap.map_or(ticks.wall - 1, |ms| ticks.wall + ms);
            ticks.wake(ticks.last + POLL, wall, ticks.sample);
            assert_eq!(judge_ask(&ask, ticks.last, &ticks), Some(Status::Healthy));
            assert_eq!(ticks.stalled, 0);
        }
    }

    // 답 파일을 쓰는 사이 런타임이 회복되거나 눈금 하나를 놓치면 종료를 취소한다.
    #[test]
    fn cysr_1131_44_recovery_during_answer() {
        let (_, ticks) = fixture(1);
        let mut sample = ticks.sample;
        assert!(still_stalled(&ticks, sample, ticks.last));
        assert!(!still_stalled(&ticks, sample, ticks.last + POLL));
        sample.heartbeat += 1;
        assert!(!still_stalled(&ticks, sample, ticks.last));
        sample = ticks.sample;
        sample.openings += 1;
        assert!(!still_stalled(&ticks, sample, ticks.last));
    }

    // 정리가 잠금에 걸려도 무한 join하지 않고 제한 시간 뒤 종료한다.
    #[test]
    fn cysr_1131_44_cleanup_timeout() {
        use std::sync::mpsc::RecvTimeoutError;
        for result in [
            Ok(()),
            Err(RecvTimeoutError::Timeout),
            Err(RecvTimeoutError::Disconnected),
        ] {
            let waited = std::cell::Cell::new(false);
            let mut exited = false;
            finish(
                |limit| {
                    assert_eq!(limit, Duration::from_secs(5));
                    waited.set(true);
                    result
                },
                || {
                    assert!(waited.get());
                    exited = true;
                },
            );
            assert!(exited);
        }
    }

    fn scratch(name: &str, run: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(format!("cysr-44-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        run(&dir);
        fs::remove_dir_all(dir).unwrap();
    }

    // 깨진 JSON·중복 칸·알 수 없는 쓴 이·상한 뒤 공백은 부탁이 아니다.
    #[test]
    fn cysr_1131_44_broken_or_long() {
        scratch("broken", |dir| {
            let (mut ask, _) = fixture(1);
            let path = dir.join(ASK);
            let valid = serde_json::to_string(&ask).unwrap();
            for bytes in [
                "{".to_owned(),
                valid.replacen('{', r#"{"nonce":"x","#, 1),
                valid.replace("cysd", "unknown"),
                valid.replace(&ask.nonce, ""),
                format!("{valid}{}", " ".repeat(LIMIT)),
            ] {
                fs::write(&path, bytes).unwrap();
                assert_eq!(read_ask(fs::File::open(&path).unwrap()), None);
            }
            ask.version = "x".repeat(LIMIT);
            assert!(!publish(&path, &ask));
            assert!(!publish(&dir.join(ANSWER), &ask.version));
        });
    }

    // 폴더나 파일 권한이 불명확하면 무시하고 사람이 권한을 복구한 뒤 다시 읽는다.
    #[test]
    fn cysr_1131_44_access_and_retry() {
        scratch("access", |dir| {
            let (ask, _) = fixture(1);
            assert!(publish(&dir.join(ASK), &ask));
            assert_eq!(load(dir, UNIX_EPOCH, |_, is_dir| is_dir), None);
            assert_eq!(load(dir, UNIX_EPOCH, |_, is_dir| !is_dir), None);
            let stamp = fs::metadata(dir.join(ASK)).unwrap().modified().unwrap();
            assert_eq!(load(dir, stamp, |_, _| true), None);
            assert_eq!(load(dir, UNIX_EPOCH, |_, _| true).as_ref(), Some(&ask));
            assert_eq!(millis(UNIX_EPOCH + POLL), Some(5_000));
            let me = "S-1-5-21-1-2-3-1001";
            let sd = |sid| format!("O:{me}D:AI(A;OICIID;FA;;;{sid})");
            assert!(!cys::update::sd_is_private(&sd("WD"), me));
            assert!(cys::update::sd_is_private(&sd(me), me));
        });
    }

    // 기록 실패는 종료 허가가 아니다. 다시 쓰면 같은 nonce와 실제 관측값을 내보낸다.
    #[test]
    fn cysr_1131_44_answer() {
        scratch("answer", |dir| {
            let (ask, _) = fixture(1);
            let path = dir.join(ANSWER);
            let answer = Answer {
                nonce: &ask.nonce,
                pid: 7,
                status: Status::Leaving,
                idle: 0,
                heartbeat: 12,
            };
            let blocked = dir.join("blocked");
            fs::create_dir(&blocked).unwrap();
            assert!(!publish(&blocked, &answer));
            assert!(publish(&path, &answer));
            let got: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert_eq!(got, serde_json::json!({
                "nonce": ask.nonce, "pid": 7, "status": "leaving", "idle": 0, "heartbeat": 12
            }));
        });
    }
}
