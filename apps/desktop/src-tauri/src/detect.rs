//! First-run detection: what Duskie can set up without asking the user
//! to type anything. Search folders are the standard ones that exist.

use std::path::PathBuf;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub path: String,
    pub label: String,
    /// Git repos found in it (code folders only).
    pub repos: usize,
}

/// Standard folders worth searching that exist on this PC.
pub fn search_folders() -> Vec<Folder> {
    let mut out = Vec::new();
    let mut add = |p: Option<PathBuf>, label: &str| {
        if let Some(p) = p.filter(|p| p.is_dir())
            && !out
                .iter()
                .any(|f: &Folder| f.path == p.display().to_string())
        {
            out.push(Folder {
                path: p.display().to_string(),
                label: label.into(),
                repos: 0,
            });
        }
    };
    add(dirs::document_dir(), "Documents");
    add(dirs::desktop_dir(), "Desktop");
    add(dirs::download_dir(), "Downloads");
    add(
        dirs::home_dir().map(|h| h.join("OneDrive").join("Documents")),
        "OneDrive Documents",
    );
    add(dirs::home_dir().map(|h| h.join("Notes")), "Notes");
    out
}
