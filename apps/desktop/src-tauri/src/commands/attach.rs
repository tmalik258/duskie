//! Managed copies of files pasted, dropped or picked in Ask.

use super::CmdResult;
use tauri::Manager;

const MAX_ATTACHMENT_BYTES: usize = 20 * 1024 * 1024;

/// Saves `data` as `name` in Duskie's attachment folder and returns its path.
#[tauri::command]
pub async fn save_attachment(
    app: tauri::AppHandle,
    name: String,
    data: Vec<u8>,
) -> CmdResult<String> {
    if data.len() > MAX_ATTACHMENT_BYTES {
        return Err("Attachments must be 20 MB or smaller.".into());
    }
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("duskie-attachments");
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}-{}", ulid::Ulid::new(), clean(&name)));
        std::fs::write(&path, data).map_err(|e| e.to_string())?;
        Ok(path.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn managed_name(name: &str) -> bool {
    name.split_once('-').is_some_and(|(id, rest)| {
        id.parse::<ulid::Ulid>().is_ok() && !rest.is_empty() && clean(rest) == rest
    })
}

fn remove_unreferenced(app: &tauri::AppHandle, path: &std::path::Path) -> CmdResult<()> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("duskie-attachments");
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if path.parent() != Some(dir.as_path()) || !managed_name(name) {
        return Err("Not a managed attachment".into());
    }
    let state = app.state::<crate::state::AppState>();
    let storage = crate::state::lock(&state.storage);
    if !storage.chat_references(name).map_err(|e| e.to_string())? {
        match std::fs::remove_file(dir.join(name)) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn discard_attachment(app: tauri::AppHandle, path: String) -> CmdResult<()> {
    super::off_ui(move || remove_unreferenced(&app, std::path::Path::new(&path))).await?
}

/// On deletion, only consider uploads mentioned by the deleted chats. At startup
/// also reclaim abandoned drafts and evicted chats after a one-day grace period.
pub(crate) fn clean_uploads(app: &tauri::AppHandle, removed: &[String]) {
    let Ok(root) = app.path().app_local_data_dir() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(root.join("duskie-attachments")) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !managed_name(&name) {
            continue;
        }
        let expired = removed.is_empty()
            && entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age.as_secs() >= 86400);
        if (expired || removed.iter().any(|chat| chat.contains(&name)))
            && let Err(e) = remove_unreferenced(app, &entry.path())
        {
            log::warn!("Could not clean attachment: {e}");
        }
    }
}

/// A file picker opened from the island is up (`open`) or closed.
#[tauri::command]
pub fn island_dialog(app: tauri::AppHandle, open: bool) {
    crate::island::dialog_open(&app, open);
}

/// A file name without separators or spaces, so `@path` stays one word.
fn clean(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.trim_matches('_').is_empty() {
        "file".into()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cleanup_only_accepts_generated_names() {
        let id = ulid::Ulid::new();
        assert!(super::managed_name(&format!("{id}-photo.png")));
        assert!(!super::managed_name("notes.txt"));
        assert!(!super::managed_name(&format!("{id}-../notes.txt")));
    }

    #[test]
    fn names_stay_one_word() {
        assert_eq!(super::clean("my shot (1).png"), "my_shot__1_.png");
        assert_eq!(super::clean("a/b"), "a_b");
        assert_eq!(super::clean("   "), "file");
    }
}
