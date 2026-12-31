//! ★1.1.30(TICKET=cysr1130-vendcore-1230 N2 ㉮) 새 판이 사용자가 고친 파일을 새 것으로 바꿨으면 **한 번** 말한다.
//!
//! 팩을 바꾸는 쪽(`cys init-pack` · 데몬 첫 켜기)은 고친 내용을 `<파일>.user` 로 남기고 병합 대기 장부(`.merge-pending.json`)에 적는다 —
//! 그런데 앱은 끝난 코드만 봐서 창에 아무 말이 없었다. 여기서는 장부를 **읽기만** 하고, 알린 것은 `state/pack-kept-told.json` 에 적는다.
//! 이번 판이 적은 것만 본다(옛 판이 남긴 줄이 한꺼번에 뜨지 않게).

use serde_json::{json, Map, Value};
use std::path::Path;

/// 화면(`ui/src/main.ts` showOnboardNotice)과 같은 문자열.
pub const KIND: &str = "pack-kept";
const TOLD_FILE: &str = "pack-kept-told.json";
const NAMES_MAX: usize = 3;

/// 이번 판이 바꿨고 사본이 남아 있는, 아직 안 알린 파일들 — (파일, 장부의 때).
fn fresh(pack: &Path, pending: &Map<String, Value>, version: &str, told: &Map<String, Value>) -> Vec<(String, Value)> {
    pending
        .iter()
        .filter(|(rel, e)| {
            matches!(e["kind"].as_str(), Some("healed" | "conflicted"))
                && e["reason"].as_str() != Some("revert-merge") // 되돌린 것은 거꾸로다: 제자리 = 고치신 글 · .user = 병합본
                && e["side"].as_str().is_some_and(|s| s.ends_with(".user") && pack.join(s).is_file())
                && e["version"].as_str() == Some(version)
                && told.get(rel.as_str()) != Some(&e["ts"])
        })
        .map(|(rel, e)| (rel.clone(), e["ts"].clone()))
        .collect()
}

fn message(files: &[(String, Value)]) -> String {
    let names: Vec<&str> = files.iter().take(NAMES_MAX).map(|(r, _)| r.as_str()).collect();
    let more = if files.len() > NAMES_MAX { format!(" 외 {}개", files.len() - NAMES_MAX) } else { String::new() };
    format!(
        "새 판으로 바꾸면서 고쳐 쓰시던 파일 {}개를 새 것으로 바꿨어요: {}{more}. 고치신 내용은 지우지 않고 바로 옆에 이름 끝에 .user 를 붙여 두었어요. \
         되살리고 싶으면 마스터에게 「내가 고친 파일 되살려 줘」라고 말해 주세요. / \
         The new version replaced {} file(s) you had changed. Your text is kept next to each one, with .user at the end of its name. \
         To bring it back, tell your master: \"bring back the files I changed\".",
        files.len(),
        names.join(", "),
        files.len()
    )
}

/// 알릴 말(없으면 None). 알렸다는 기록을 **먼저** 적고, 못 적으면 말하지 않는다(켤 때마다 되풀이되지 않게).
pub fn take(pack: &Path, version: &str) -> Option<String> {
    let told_path = pack.join("state").join(TOLD_FILE);
    let mut told: Map<String, Value> =
        std::fs::read(&told_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let files = fresh(pack, &cys::pack::load_merge_pending(pack), version, &told);
    if files.is_empty() {
        return None;
    }
    for (rel, ts) in &files {
        told.insert(rel.clone(), ts.clone());
    }
    let _ = std::fs::create_dir_all(pack.join("state"));
    cys::atomic_write_json(&told_path, &json!(told)).ok()?;
    Some(message(&files))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 적색→녹색: 이번 판이 바꾼 고친 파일을 한 번 말한다. 옛 판의 줄 · 사본이 없는 줄 · 그대로 둔 줄은 말하지 않는다.
    #[test]
    fn a_replaced_file_is_told_once_and_only_for_this_version() {
        let pack = std::env::temp_dir().join(format!("cys-packkept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack);
        std::fs::create_dir_all(&pack).unwrap();
        let mut p = json!({
            "hooks/a.sh": {"kind": "healed", "side": "hooks/a.sh.user", "version": "9.9.9", "ts": 10},
            "bin/old.py": {"kind": "healed", "side": "bin/old.py.user", "version": "9.9.8", "ts": 1},
            "directives/W.md": {"kind": "new", "side": "directives/W.md.new", "version": "9.9.9", "ts": 10},
            "bin/gone.py": {"kind": "healed", "side": "bin/gone.py.user", "version": "9.9.9", "ts": 10},
            "bin/lost.py": {"kind": "healed", "backup": "failed", "version": "9.9.9", "ts": 10},
        });
        let put = |p: &Value| {
            for s in p.as_object().unwrap().values().filter_map(|e| e["side"].as_str()).filter(|s| !s.contains("gone")) {
                std::fs::create_dir_all(pack.join(s).parent().unwrap()).unwrap();
                std::fs::write(pack.join(s), "고친 글").unwrap();
            }
            cys::pack::save_merge_pending(&pack, p.as_object().unwrap())
        };
        put(&p);
        let m = take(&pack, "9.9.9").expect("말이 없다");
        assert!(m.contains("hooks/a.sh") && m.contains("1개") && m.contains(".user") && m.contains("마스터에게") && m.contains("kept next to") && m.contains("tell your master: \"bring back"), "{m}");
        assert!(!m.contains("old.py") && !m.contains("W.md") && !m.contains("lost.py") && !m.contains("gone.py"), "{m}");
        assert_eq!(take(&pack, "9.9.9"), None, "두 번 말했다");
        p["hooks/a.sh"]["ts"] = json!(20);
        for i in 0..4 {
            p[format!("bin/n{i}.py")] = json!({"kind": "conflicted", "side": format!("bin/n{i}.py.user"), "version": "9.9.9", "ts": 20});
        }
        put(&p);
        let m = take(&pack, "9.9.9").expect("다시 바뀐 것을 말하지 않았다");
        assert!(m.contains("5개") && m.contains("외 2개"), "{m}");
        let _ = std::fs::remove_dir_all(&pack);
    }

    /// 적색→녹색(이음새 읽기 ㉮): 사용자가 병합을 되돌린 파일은 말하지 않는다 — 고치신 글은 제자리에 있고 `.user` 는 병합본이라, 말하면 반대로 안내한다.
    #[test]
    fn a_reverted_merge_is_not_told_as_a_replaced_file() {
        let pack = std::env::temp_dir().join(format!("cys-packkept-rev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack);
        std::fs::create_dir_all(&pack).unwrap();
        let row = |kind: &str, reason: Option<&str>, f: &str| {
            std::fs::write(pack.join(format!("{f}.user")), "글").unwrap();
            json!({"kind": kind, "side": format!("{f}.user"), "reason": reason, "version": "9.9.9", "ts": 10})
        };
        let p = json!({"a.md": row("healed", None, "a.md"), "b.md": row("conflicted", Some("merge-failed"), "b.md"), "c.md": row("conflicted", Some("revert-merge"), "c.md")});
        let got: Vec<String> = fresh(&pack, p.as_object().unwrap(), "9.9.9", &Map::new()).into_iter().map(|(f, _)| f).collect();
        assert_eq!(got, ["a.md", "b.md"]);
        let _ = std::fs::remove_dir_all(&pack);
    }

    /// 배선: 팩을 바꾼 뒤에 부르고, 화면이 같은 이름으로 받는다.
    #[test]
    fn it_is_wired_after_the_pack_change_and_to_the_window() {
        let main = include_str!("main.rs");
        let apply = main.find("maybe_apply_pending_update(&handle, boot_hold, init_ok);").expect("팩 바꾸기 자리");
        let told = main.find("packkept::take(").expect("부르는 자리");
        assert!(told > apply, "팩을 바꾸기 앞에 봤다");
        assert!(include_str!("../../ui/src/main.ts").contains(&format!("kind === \"{KIND}\"")), "화면이 받지 않는다");
    }
}
