//! Registry operations are local, single-use and independent of chat history.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use ulid::Ulid;
type R<T> = Result<T, String>;
mod model;
mod policy;
use model::*;
#[cfg(windows)]
mod native;
#[cfg(not(windows))]
mod native {
    use super::*;
    pub fn read(_: &Scope, _: bool) -> R<Tree> {
        Err("Registry assistance requires Windows.".into())
    }
    pub fn apply(_: &Plan) -> R<()> {
        Err("Windows only.".into())
    }
    pub fn crypt(_: &[u8], _: bool) -> R<Vec<u8>> {
        Err("Windows only.".into())
    }
    pub fn elevate(_: &str, _: &str) -> R<()> {
        Err("Windows only.".into())
    }
}
const LIFE: i64 = 30 * 86400;
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
fn folder() -> R<PathBuf> {
    let dir = dirs::data_local_dir()
        .ok_or("Local data unavailable.")?
        .join("Duskie")
        .join("RegistryHistory");
    fs::create_dir_all(&dir).map_err(|_| "Cannot access Registry history.")?;
    Ok(dir)
}
fn valid(id: &str) -> R<Ulid> {
    let parsed = id.parse::<Ulid>().map_err(|_| "Invalid backup ID.")?;
    if parsed.to_string() != id {
        return Err("Invalid backup ID.".into());
    }
    Ok(parsed)
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn load(dir: &Path, id: &str) -> R<(Plan, String)> {
    valid(id)?;
    let path = dir.join(format!("{id}.backup"));
    let meta = fs::symlink_metadata(&path).map_err(|_| "Backup no longer available.")?;
    if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
        return Err("Invalid backup.".into());
    }
    let bytes = fs::read(path).map_err(|_| "Backup unavailable.")?;
    let data = native::crypt(&bytes, false)?;
    let (saved, plan): (String, Plan) =
        serde_json::from_slice(&data).map_err(|_| "Invalid backup format.")?;
    if saved != id {
        return Err("Mismatched backup.".into());
    }
    Ok((plan, hash(&bytes)))
}
fn save(dir: &Path, id: &str, plan: &Plan) -> R<String> {
    use std::io::Write;
    let data = serde_json::to_vec(&(id, plan)).map_err(|_| "Backup failed.")?;
    let bytes = native::crypt(&data, true)?;
    let mut file = fs::File::create_new(dir.join(format!("{id}.backup")))
        .map_err(|_| "Cannot create a backup.")?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Backup incomplete.")?;
    drop(file);
    let (verified, digest) = load(dir, id)?;
    if &verified != plan || digest != hash(&bytes) {
        return Err("Backup verification failed.".into());
    }
    Ok(digest)
}
fn expired(created: i64, time: i64, pinned: bool) -> bool {
    !pinned && time - created >= LIFE
}
// Bind the verified after-image to the exact encrypted backup. New keys
// inherit their permissions from Windows, so capture those after commit.
fn verified_backup(dir: &Path, id: &str) -> R<(Plan, String)> {
    let (mut plan, digest) = load(dir, id)?;
    let path = dir.join(format!("{id}.ok"));
    let meta = fs::symlink_metadata(&path).map_err(|_| "Missing verification record.")?;
    if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
        return Err("Invalid verification record.".into());
    }
    let record = fs::read(path).map_err(|_| "Missing verification record.")?;
    let (original, after): (String, Tree) = serde_json::from_slice(&native::crypt(&record, false)?)
        .map_err(|_| "Invalid verification record.")?;
    if original != digest || !matches_result(&plan, &after) {
        return Err("Verification record does not match this backup.".into());
    }
    plan.after = after;
    Ok((plan, hash(&record)))
}
fn record_result(dir: &Path, id: &str, digest: &str, actual: &Tree) -> R<()> {
    use std::io::Write;
    let serialized =
        serde_json::to_vec(&(digest, actual)).map_err(|_| "Could not record verified result.")?;
    let bytes = native::crypt(&serialized, true)?;
    let mut file = fs::File::create_new(dir.join(format!("{id}.ok")))
        .map_err(|_| "Change applied. Could not record verification.")?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Change applied. Verification record incomplete.")?;
    drop(file);
    verified_backup(dir, id)?;
    Ok(())
}
fn marker(dir: &Path, id: &str, suffix: &str) -> R<()> {
    fs::File::create_new(dir.join(format!("{id}.{suffix}")))
        .map_err(|_| "Cannot update backup status.")?;
    Ok(())
}
fn remove(dir: &Path, id: &str, suffix: &str) -> R<()> {
    fs::remove_file(dir.join(format!("{id}.{suffix}")))
        .map_err(|_| "Cannot remove backup file.".into())
}
fn cleanup(dir: &Path, time: i64) -> R<Vec<Value>> {
    let mut rows = vec![];
    for entry in fs::read_dir(dir).map_err(|_| "Cannot list Registry history.")? {
        let path = entry.map_err(|_| "Cannot read backup metadata.")?.path();
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if !matches!(ext, "backup" | "expired") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(parsed) = valid(id) else { continue };
        let created = (parsed.timestamp_ms() / 1000) as i64;
        let pinned = dir.join(format!("{id}.pin")).is_file();
        let mut status = if ext == "expired" {
            "expired"
        } else if dir.join(format!("{id}.ok")).is_file() {
            "verified"
        } else {
            "unverified"
        };
        if ext == "backup" && expired(created, time, pinned) {
            if !dir.join(format!("{id}.expired")).exists() {
                marker(dir, id, "expired")?;
            }
            remove(dir, id, "backup")?;
            let _ = remove(dir, id, "ok");
            status = "expired";
        }
        let action = if status == "expired" {
            "Backup expired".into()
        } else {
            load(dir, id)
                .map(|(p, _)| {
                    format!(
                        "{} · {}",
                        p.action,
                        if p.scope.roots.first().is_some_and(|s| s.starts_with("HKLM")) {
                            "Everyone"
                        } else {
                            "Only you"
                        }
                    )
                })
                .unwrap_or_else(|_| "Unreadable backup".into())
        };
        rows.push(
            json!({"id":id,"created":created,"pinned":pinned,"status":status,"action":action}),
        );
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r["created"].as_i64()));
    rows.dedup_by(|a, b| a["id"] == b["id"]);
    Ok(rows)
}
static LOCK: Mutex<()> = Mutex::new(());
pub fn start_cleanup() {
    std::thread::spawn(|| {
        loop {
            if let Ok(_guard) = LOCK.lock()
                && let Ok(dir) = folder()
            {
                let _ = cleanup(&dir, now());
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}
fn matches_result(plan: &Plan, result: &Tree) -> bool {
    result.len() == plan.after.len()
        && plan.after.iter().all(|(p, n)| {
            result
                .get(p)
                .is_some_and(|v| n.values == v.values && (n.acl.is_empty() || n.acl == v.acl))
        })
}
struct Pending {
    token: String,
    at: Instant,
    plan: Plan,
    source: Option<(String, String)>,
}
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
fn authorize(slot: &mut Option<Pending>, q: &Request) -> R<Pending> {
    let item = slot.take().ok_or("Preview expired. Review again.")?;
    if item.at.elapsed() >= Duration::from_secs(120) || item.token != q.token {
        return Err("Preview expired. Review again.".into());
    }
    if item.plan.scope.advanced() && !q.confirm.split_whitespace().any(|s| s == "CHANGE") {
        return Err("Extra confirmation required.".into());
    }
    if item.plan.overwrite && !q.confirm.split_whitespace().any(|s| s == "REPLACE") {
        return Err("Conflict confirmation required.".into());
    }
    Ok(item)
}
fn execute(dir: &Path, item: Pending) -> R<Value> {
    if let Some((id, digest)) = item.source
        && (verified_backup(dir, &id)?.1 != digest || !dir.join(format!("{id}.ok")).exists())
    {
        return Err("Backup changed or expired. Review again.".into());
    }
    let plan = item.plan;
    plan.validate()?;
    if native::read(&plan.scope, true)? != plan.before {
        return Err("Registry changed since preview. Review again.".into());
    }
    let id = Ulid::new().to_string();
    let digest = save(dir, &id, &plan)?;
    let result = match native::apply(&plan) {
        Err(e) if e == "Access denied" && plan.scope.roots[0].starts_with("HKLM\\") => {
            native::elevate(&id, &digest)
        }
        other => other,
    };
    if let Err(e) = result {
        if native::read(&plan.scope, true).is_ok_and(|t| t == plan.before) {
            let _ = remove(dir, &id, "backup");
        }
        return Err(e);
    }
    let actual = native::read(&plan.scope, true)
        .map_err(|_| "Committed but not verified. Backup retained.")?;
    if !matches_result(&plan, &actual) {
        return Err("Result changed before verification. Backup retained.".into());
    }
    record_result(dir, &id, &digest, &actual)?;
    let changed = plan
        .before
        .keys()
        .chain(plan.after.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|p| plan.before.get(*p) != plan.after.get(*p))
        .count();
    Ok(
        json!({"message":format!("Verified {changed} changed keys. {} conflicts skipped. Backup saved.",plan.conflicts.iter().filter(|c|!plan.overwrite||c.ends_with("Skipped.")).count())}),
    )
}
fn request(dir: &Path, q: Request) -> R<Value> {
    let history = cleanup(dir, now())?;
    let mut slot = PENDING.lock().map_err(|_| "Review unavailable.")?;
    if q.op == "history" {
        return Ok(json!({"history":history}));
    }
    if q.op == "cancel" {
        if slot.as_ref().is_some_and(|p| p.token == q.token) {
            *slot = None
        }
        return Ok(json!({}));
    }
    if q.op == "apply" {
        return execute(dir, authorize(&mut slot, &q)?);
    }
    *slot = None;
    if matches!(q.op.as_str(), "pin" | "unpin" | "forget") {
        valid(&q.id)?;
        if !history.iter().any(|r| r["id"] == q.id) {
            return Err("Unknown backup.".into());
        }
        match q.op.as_str() {
            "pin" => {
                load(dir, &q.id)?;
                marker(dir, &q.id, "pin")?;
            }
            "unpin" => remove(dir, &q.id, "pin")?,
            _ => {
                if q.confirm != "DELETE" {
                    return Err("Confirm backup deletion.".into());
                }
                for suffix in ["backup", "ok", "pin", "expired"] {
                    if dir.join(format!("{}.{suffix}", q.id)).exists() {
                        remove(dir, &q.id, suffix)?;
                    }
                }
            }
        }
        return Ok(json!({"history":cleanup(dir,now())?}));
    }
    let mut source = None;
    let plan = if q.op == "restore" {
        let (saved, digest) = verified_backup(dir, &q.id)?;
        if !dir.join(format!("{}.ok", q.id)).exists() {
            return Err("Unverified changes cannot be restored automatically.".into());
        }
        saved.validate()?;
        source = Some((q.id.clone(), digest));
        let current = native::read(&saved.scope, true)?;
        saved.restore(current, q.conflicts)?
    } else {
        let scope = Scope::from_request(&q)?;
        let before = native::read(&scope, q.op != "inspect")?;
        if q.op == "inspect" {
            return Ok(
                json!({"current":describe(&scope,&before),"effect":policy::effect(&scope.roots[0],&q.name)}),
            );
        }
        Plan::edit(&q, scope, before)?
    };
    let scope = &plan.scope;
    let path = &scope.roots[0];
    let unchanged = plan.before == plan.after;
    if !unchanged {
        plan.validate()?;
    }
    let token = Ulid::new().to_string();
    let label = scope.name.as_deref().unwrap_or("");
    let preview = json!({"token":if unchanged{""}else{&token},"current":describe(scope,&plan.before),"proposed":describe(scope,&plan.after),"action":plan.action,"target":scope.roots.join(" → "),"name":scope.name,"system":path.starts_with("HKLM"),"effect":policy::effect(path,label),"advanced":scope.advanced(),"conflicts":plan.conflicts,"overwrite":plan.overwrite});
    if !unchanged {
        *slot = Some(Pending {
            token,
            at: Instant::now(),
            plan,
            source,
        })
    }
    Ok(preview)
}
#[tauri::command]
pub async fn registry_request(window: tauri::WebviewWindow, request_data: Request) -> R<Value> {
    if window.label() != crate::island::LABEL {
        return Err("Open Registry from Ask.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = LOCK.lock().map_err(|_| "Registry busy.")?;
        request(&folder()?, request_data)
    })
    .await
    .map_err(|_| "Registry operation interrupted.".to_string())?
}
#[cfg(windows)]
pub fn helper() -> i32 {
    if native::review_elevated().is_ok() {
        0
    } else {
        1
    }
}
#[cfg(not(windows))]
pub fn helper() -> i32 {
    1
}

#[cfg(test)]
mod tests;

// A model can request only named public preferences. Unknown, missing or
// malformed values never echo a key, a path, the raw input or a Windows error.
pub const PRESETS: &[(&str, &str)] = &[
    (
        "HideFileExt",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
    ),
    (
        "Hidden",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
    ),
    (
        "ShowSecondsInSystemClock",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
    ),
    (
        "AppsUseLightTheme",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
    ),
    (
        "SystemUsesLightTheme",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
    ),
];
pub fn supported(name: &str, value: u64) -> bool {
    PRESETS.iter().any(|(key, _)| *key == name)
        && if name == "Hidden" {
            matches!(value, 1 | 2)
        } else {
            value <= 1
        }
}
fn filtered(name: &str, data: Option<&Data>) -> String {
    let Some((key, path)) = PRESETS.iter().find(|(n, _)| *n == name) else {
        return "Open Registry in Ask for a private review.".into();
    };
    let mode = data
        .and_then(Data::number)
        .filter(|v| supported(name, u64::from(*v)));
    let value = mode
        .map(|n| n.to_string())
        .unwrap_or_else(|| "unavailable or not set".into());
    format!(
        "{key} = {value}. {} Select Registry in Ask to review changes. No edit has been made.",
        policy::effect(path, key)
    )
}
pub fn for_model(name: &str) -> String {
    let Some((key, path)) = PRESETS.iter().find(|(n, _)| *n == name) else {
        return filtered("", None);
    };
    let scope = Scope {
        roots: vec![path.to_string()],
        name: Some(key.to_string()),
    };
    let tree = native::read(&scope, false).unwrap_or_default();
    filtered(name, tree.get(*path).and_then(|node| node.values.get(*key)))
}
pub fn cancel() {
    if let Ok(mut s) = PENDING.try_lock() {
        *s = None;
    }
}
