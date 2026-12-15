//! Ask chats, answers and proposals.

use super::*;

#[tauri::command]
pub async fn ai_status(app: AppHandle) -> Vec<ai::ProviderStatus> {
    ai::status(&app).await
}

#[tauri::command]
pub fn ai_chat(
    app: AppHandle,
    id: String,
    messages: Vec<duskie_ai::Message>,
    attach: ai::Attach,
    local_only: bool,
) {
    ai::chat(&app, id, messages, attach, local_only);
}

/// Installed code editors and the one projects open in.
#[tauri::command]
pub async fn editors_list(app: AppHandle) -> crate::editors::Editors {
    // Reads the registry and looks for editors on disk: off the UI thread.
    tauri::async_runtime::spawn_blocking(move || crate::editors::list(&app))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub fn ai_cancel(app: AppHandle, id: String) {
    ai::cancel(&app, &id);
}

/// Shows an answer that was started early, at a pause in speech.
#[tauri::command]
pub fn ai_release(app: AppHandle, id: String) {
    ai::release(&app, &id);
}

#[tauri::command]
pub fn timing_record(app: AppHandle, name: String, ms: u64) {
    crate::timings::record(&app, &name, ms);
}

#[tauri::command]
pub fn timings_recent(app: AppHandle) -> Vec<crate::timings::Timing> {
    crate::timings::recent(&app, 60)
}

/// Turns the island into Ask mode, optionally with a prompt.
#[tauri::command]
pub async fn ask_open(app: AppHandle, prompt: Option<String>, ask: bool) {
    // Opening Ask reads the clipboard before taking focus.
    if let Err(err) = tauri::async_runtime::spawn_blocking(move || {
        ask::open(
            &app,
            ask::Open {
                prompt,
                ask,
                ..Default::default()
            },
        );
    })
    .await
    {
        log::error!("could not open Ask: {err}");
    }
}

/// Shows welcome when the island is ready and onboarding is not done yet.
#[tauri::command]
pub fn ask_ensure_welcome(app: AppHandle) {
    ask::ensure_welcome(&app);
}

/// Parks welcome until the user hovers the island again (does not finish onboarding).
#[tauri::command]
pub fn ask_defer_welcome(app: AppHandle) {
    ask::defer_welcome(&app);
}

/// Brings a parked welcome back, e.g. once what it was waiting for is done.
#[tauri::command]
pub fn ask_resume_welcome(app: AppHandle) {
    ask::resume_welcome(&app);
}

#[tauri::command]
pub fn ask_close(app: AppHandle) {
    ask::close(&app);
}

/// Moves what an earlier action created to the Recycle Bin.
#[tauri::command]
pub fn action_undo(app: AppHandle, id: i64) -> CmdResult<String> {
    crate::undo::undo(&app, id)
}

/// Runs an action Ask offered as a button, after the user tapped it.
#[tauri::command]
pub async fn ai_run_proposal(app: AppHandle, id: String) -> CmdResult<crate::ask_tools::Ran> {
    crate::ask_tools::run_proposal(&app, &id).await
}

/// Opens a file, folder or web link from an answer (a clicked link).
/// Programs are never started this way.
#[tauri::command]
pub async fn ai_open_link(app: AppHandle, target: String) -> CmdResult<String> {
    crate::ask_tools::open_target(&app, &target).await
}

/// Recent Ask conversations, newest first.
#[tauri::command]
pub async fn chats_list(app: AppHandle) -> CmdResult<Vec<duskie_core::ChatSummary>> {
    tauri::async_runtime::spawn_blocking(move || {
        lock(&app.state::<AppState>().storage)
            .recent_chats(u32::MAX)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A saved conversation's turns, as the UI saved them.
#[tauri::command]
pub async fn chat_get(app: AppHandle, id: String) -> CmdResult<serde_json::Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let text = lock(&app.state::<AppState>().storage)
            .chat_turns(&id)
            .map_err(|e| e.to_string())?
            .ok_or("That conversation is gone")?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Masks secrets in every string of a saved chat, so history never keeps them.
fn mask_strings(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::String(s) => {
            if let std::borrow::Cow::Owned(m) = duskie_sensors::classify::mask(s) {
                *s = m;
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(mask_strings),
        serde_json::Value::Object(o) => o.values_mut().for_each(mask_strings),
        _ => {}
    }
}

#[tauri::command]
pub async fn chat_save(
    app: AppHandle,
    id: String,
    title: String,
    mut turns: serde_json::Value,
) -> CmdResult<()> {
    // Masking and writing a long chat after every answer: off the UI thread.
    tauri::async_runtime::spawn_blocking(move || {
        let title: String = duskie_sensors::classify::mask(title.trim())
            .chars()
            .take(80)
            .collect();
        mask_strings(&mut turns);
        lock(&app.state::<AppState>().storage)
            .save_chat(&id, &title, &turns.to_string())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn chat_delete(app: AppHandle, id: String) -> CmdResult<()> {
    chats_delete(app, vec![id]).await
}

#[tauri::command]
pub async fn chats_delete(app: AppHandle, ids: Vec<String>) -> CmdResult<()> {
    off_ui(move || {
        let state = app.state::<AppState>();
        let removed = lock(&state.storage)
            .delete_chats(&ids)
            .map_err(|e| e.to_string())?;
        if !removed.is_empty() {
            super::attach::clean_uploads(&app, &removed);
        }
        Ok(())
    })
    .await?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModels {
    reachable: bool,
    chat: Vec<String>,
    vision: Vec<String>,
    embed: Vec<String>,
}

/// Models on the local AI server, split into chat, vision, and search models.
#[tauri::command]
pub async fn local_models(app: AppHandle) -> LocalModels {
    let base = lock(&app.state::<AppState>().settings)
        .ai
        .local
        .base_url
        .clone();
    let Some(models) = crate::setup::ollama_models(&base).await else {
        return LocalModels {
            reachable: false,
            chat: Vec::new(),
            vision: Vec::new(),
            embed: Vec::new(),
        };
    };
    // Auto-pick vision when the suggested model is installed but unset.
    crate::setup::maybe_select_vision(&app, &models);
    split_local_models(models, true)
}

fn split_local_models(models: Vec<String>, reachable: bool) -> LocalModels {
    let mut chat = Vec::new();
    let mut vision = Vec::new();
    let mut embed = Vec::new();
    for m in models {
        if duskie_ai::is_embedding_model(&m) {
            embed.push(m);
        } else if duskie_ai::is_vision_model(&m) {
            vision.push(m);
        } else if duskie_ai::is_chat_model(&m) {
            chat.push(m);
        }
    }
    LocalModels {
        reachable,
        chat,
        vision,
        embed,
    }
}

#[cfg(test)]
mod tests {
    use super::split_local_models;

    #[test]
    fn local_models_keep_moondream_out_of_chat() {
        let models = split_local_models(
            vec![
                "moondream:latest".into(),
                "qwen3:4b".into(),
                "nomic-embed-text".into(),
            ],
            true,
        );
        assert_eq!(models.chat, ["qwen3:4b"]);
        assert_eq!(models.vision, ["moondream:latest"]);
        assert_eq!(models.embed, ["nomic-embed-text"]);
        assert!(!models.chat.iter().any(|m| m.contains("moondream")));
    }
}

/// Installed apps and files named like what is typed in Ask, no model.
#[tauri::command]
pub async fn instant_find(app: AppHandle, query: String) -> crate::instant::Results {
    tauri::async_runtime::spawn_blocking(move || crate::instant::find(&app, &query))
        .await
        .unwrap_or_default()
}

/// Starts an app picked from Ask's instant results. `private` + `browser`
/// opens that browser in an incognito/private window instead.
#[tauri::command]
pub async fn app_launch(
    app: AppHandle,
    id: String,
    private: Option<bool>,
    browser: Option<String>,
) -> CmdResult<()> {
    if private == Some(true) {
        let browser = browser.ok_or("That app is not a browser.")?;
        return crate::state::executor(&app.state::<AppState>())
            .open_browser_private(&browser)
            .map(|_| ())
            .map_err(|e| e.to_string());
    }
    let _ = app;
    tauri::async_runtime::spawn_blocking(move || duskie_actions::pc::launch_app_id(&id))
        .await
        .map_err(|e| e.to_string())?
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Opens a Windows Settings page picked from Ask's instant results; only the
/// named pages in `SETTINGS_PAGES` can open.
#[tauri::command]
pub async fn windows_settings_open(page: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        duskie_actions::pc::control("open_settings", None, Some(&page))
    })
    .await
    .map_err(|e| e.to_string())?
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Switches picked from Ask's instant results, without asking a model.
const PC_SWITCHES: &[&str] = &[
    "wifi",
    "bluetooth",
    "hotspot",
    "airplane",
    "night_light",
    "dnd",
    "dark_mode",
];

/// Turns a Windows switch on or off from Ask's instant results; returns
/// what happened, in words.
#[tauri::command]
pub async fn pc_switch(name: String, on: bool) -> CmdResult<String> {
    if !PC_SWITCHES.contains(&name.as_str()) {
        return Err(format!("{name} is not a switch"));
    }
    let what = format!("{name}_{}", if on { "on" } else { "off" });
    tauri::async_runtime::spawn_blocking(move || duskie_actions::pc::control(&what, None, None))
        .await
        .map_err(|e| e.to_string())?
        .map(|o| o.message)
        .map_err(|e| e.to_string())
}

/// Result of opening a file from Ask. When `opened` is false, there is no
/// default app — the UI should ask where to open it.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOpenResult {
    pub opened: bool,
}

/// Opens a file or folder from Ask. `how`: omit to open when a default app
/// exists (otherwise `opened: false`); `"editor"`, `"reveal"`, or `"default"`
/// to force that path. Programs/scripts are shown in their folder instead of run.
#[tauri::command]
pub async fn file_open(
    app: AppHandle,
    path: String,
    how: Option<String>,
) -> CmdResult<FileOpenResult> {
    let exec = crate::state::executor(&app.state::<AppState>());
    let action = match how.as_deref() {
        Some("editor") => "open_in_editor",
        Some("reveal") => "reveal_path",
        Some("default") => {
            if crate::ask_tools::runs_code(&path) {
                "reveal_path"
            } else {
                "open_path"
            }
        }
        _ => {
            if crate::ask_tools::runs_code(&path) {
                "reveal_path"
            } else if crate::ask_tools::has_file_association(&path) {
                "open_path"
            } else {
                return Ok(FileOpenResult { opened: false });
            }
        }
    };
    exec.run(action, &serde_json::json!({ "path": path }))
        .await
        .map(|_| FileOpenResult { opened: true })
        .map_err(|e| e.to_string())
}
