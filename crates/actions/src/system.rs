//! OS-level actions: reveal in the file manager, clipboard, processes.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use duskie_sensors::classify::{ClipKind, clip_kind};

use crate::{ActionError, Outcome, file_name};

fn fail(err: impl std::fmt::Display) -> ActionError {
    ActionError::Failed(err.to_string())
}

/// Starts a program without waiting for it and without a console window.
pub fn spawn_detached(mut cmd: Command) -> Result<(), ActionError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map(drop).map_err(fail)
}

/// Opens a folder with the user's default file manager (Files, Explorer, …).
/// Does not call explorer.exe or SHOpenFolderAndSelectItems, which always
/// force Windows Explorer even when another app is the Directory default.
pub fn open_folder_path(path: &Path) -> Result<(), ActionError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Invoke-Item uses the shell association for Directory / Folder.
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            "Invoke-Item -LiteralPath $env:DUSKIE_OPEN",
        ])
        .env("DUSKIE_OPEN", path.as_os_str())
        .creation_flags(0x0800_0000);
        cmd.spawn().map(drop).map_err(fail)
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        cmd.arg(path);
        spawn_detached(cmd)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        open::that_detached(path).map_err(fail)
    }
}

/// Opens the folder that contains `path` (or `path` itself when it is a folder)
/// in the default file manager.
pub fn reveal(path: &Path) -> Result<(), ActionError> {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        cmd.arg("-R").arg(path);
        return spawn_detached(cmd);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        open_folder_path(folder)
    }
}

pub fn set_clipboard_text(text: &str) -> Result<(), ActionError> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text))
        .map_err(fail)
}

fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// Puts the file itself on the clipboard (paste into Explorer, Slack, mail).
/// Where that is not supported, copies its path instead.
pub fn copy_file_to_clipboard(path: &Path) -> Result<Outcome, ActionError> {
    #[cfg(windows)]
    {
        let text = path.display().to_string();
        let _clip = clipboard_win::Clipboard::new_attempts(10).map_err(fail)?;
        clipboard_win::raw::empty().map_err(fail)?;
        clipboard_win::raw::set_file_list(&[text.as_str()]).map_err(fail)?;
        Ok(Outcome {
            message: format!("Copied {}", file_name(path)),
            path: None,
        })
    }
    #[cfg(not(windows))]
    {
        set_clipboard_text(&path.display().to_string())?;
        Ok(Outcome {
            message: format!("Copied the path of {}", file_name(path)),
            path: None,
        })
    }
}

/// Clears the clipboard after `delay`, but only if it still holds a secret,
/// so anything the user copied since is left alone.
pub fn clear_secret_later(delay: Duration) {
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        if clipboard_text().is_some_and(|t| clip_kind(&t) == ClipKind::Secret)
            && let Ok(mut c) = arboard::Clipboard::new()
        {
            let _ = c.clear();
        }
    });
}

pub fn format_json_clipboard(minify: bool) -> Result<Outcome, ActionError> {
    let text = clipboard_text().ok_or_else(|| ActionError::Failed("clipboard is empty".into()))?;
    let value: serde_json::Value = serde_json::from_str(text.trim())
        .map_err(|e| ActionError::Failed(format!("not valid JSON: {e}")))?;
    let out = if minify {
        serde_json::to_string(&value)
    } else {
        serde_json::to_string_pretty(&value)
    }
    .map_err(fail)?;
    set_clipboard_text(&out)?;
    Ok(Outcome {
        message: if minify {
            "JSON minified"
        } else {
            "JSON formatted"
        }
        .into(),
        path: None,
    })
}

pub fn kill_port(port: u16) -> Result<Outcome, ActionError> {
    let owner = listeners::get_process_by_port(port, listeners::Protocol::TCP)
        .map_err(|_| ActionError::Failed(format!("nothing is listening on port {port}")))?;
    let mut sys = sysinfo::System::new();
    let pid = sysinfo::Pid::from_u32(owner.pid);
    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    let process = sys
        .process(pid)
        .ok_or_else(|| ActionError::Failed(format!("process {} already exited", owner.pid)))?;
    if !process.kill() {
        return Err(ActionError::Failed(format!(
            "could not stop {} (PID {})",
            owner.name, owner.pid
        )));
    }
    Ok(Outcome {
        message: format!("Stopped {} (PID {}) on port {port}", owner.name, owner.pid),
        path: None,
    })
}

/// Opens a Windows settings page or tool from a fixed list; skills can
/// never pass an arbitrary URI or program here.
pub fn open_system_page(page: &str) -> Result<Outcome, ActionError> {
    // Every Settings page lives in one table (`pc::SETTINGS_PAGES`); only
    // Task Manager, which is a program, is handled here.
    let uri = match page {
        "taskmgr" => {
            if !cfg!(windows) {
                return Err(ActionError::Failed("Task Manager is a Windows tool".into()));
            }
            spawn_detached(std::process::Command::new("taskmgr.exe"))?;
            return Ok(Outcome::msg("Opened Task Manager"));
        }
        other => crate::pc::settings_uri(other)
            .ok_or_else(|| ActionError::Invalid(format!("unknown system page {other}")))?,
    };
    if !cfg!(windows) {
        return Err(ActionError::Failed(
            "Windows settings pages need Windows".into(),
        ));
    }
    open::that_detached(uri).map_err(|e| ActionError::Failed(e.to_string()))?;
    Ok(Outcome::msg("Opened Settings"))
}

/// Output a command may return, at most.
const MAX_OUT: usize = 6_000;
const RUN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Unix ping runs until stopped; give it a count.
fn bounded(cmd: &str) -> String {
    let lower = cmd.to_lowercase();
    if cfg!(not(windows)) && lower.starts_with("ping ") && !lower.contains(" -c") {
        return format!("ping -c 4 {}", cmd[5..].trim());
    }
    cmd.to_owned()
}

/// Runs a command through the PC's shell, capped in time and length.
/// Registry work has a separate review flow. Check again at execution
/// because a proposal may have been persisted by an older version.
pub fn requires_registry_review(cmd: &str) -> bool {
    let s: String = cmd
        .chars()
        .filter(|c| !matches!(c, '\u{60}' | '\'' | '"' | '^'))
        .collect::<String>()
        .to_ascii_lowercase();
    let words = s.split(|c: char| !c.is_ascii_alphanumeric() && c != '-');
    words.into_iter().any(|w| {
        matches!(
            w,
            "reg"
                | "regedit"
                | "regedt32"
                | "regini"
                | "regsvr32"
                | "regsave"
                | "winreg"
                | "stdregprov"
                | "sc"
                | "set-service"
                | "new-service"
                | "remove-service"
                | "bcdedit"
                | "invoke-expression"
                | "iex"
                | "encodedcommand"
                | "-enc"
                | "-encodedcommand"
                | "start-process"
                | "pwsh"
                | "powershell"
                | "cmd"
                | "wscript"
                | "cscript"
                | "rundll32"
        )
    }) || [
        "hklm",
        "hkcu",
        "hkcr",
        "hkcc",
        "hku:",
        "hkey_",
        "registry",
        "itemproperty",
        "-encoded",
        "frombase64string",
        "-enc ",
        ".reg ",
        ".reg\"",
        "reg.exe",
        "regedit.exe",
        "-executionpolicy",
        "set-acl",
        "get-acl",
    ]
    .iter()
    .any(|p| s.contains(p))
}

pub fn run_shell(cmd: &str) -> Result<String, String> {
    if requires_registry_review(cmd) {
        return Err("Open Registry in Ask for a separate review.".into());
    }
    let cmd = bounded(cmd);
    let mut c = if cfg!(windows) {
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &cmd]);
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.args(["-c", &cmd]);
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let child = c
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let out = rx
        .recv_timeout(RUN_TIMEOUT)
        .map_err(|_| "it took longer than 30 seconds".to_owned())?
        .map_err(|e| e.to_string())?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() {
        text.push('\n');
        text.push_str(err.trim());
    }
    if text.len() > MAX_OUT {
        let cut = (0..=MAX_OUT)
            .rev()
            .find(|i| text.is_char_boundary(*i))
            .unwrap_or(0);
        text.truncate(cut);
        text.push_str("\n...cut");
    }
    Ok(if text.trim().is_empty() {
        format!("Ran, no output (exit {}).", out.status.code().unwrap_or(-1))
    } else {
        text
    })
}
