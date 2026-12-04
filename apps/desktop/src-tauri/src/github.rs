use std::time::{Duration, Instant};

/// Read local credentials without an API request. A network outage is not a logout.
pub async fn gh_signed_in() -> bool {
    static AT: tokio::sync::Mutex<Option<(Instant, bool)>> = tokio::sync::Mutex::const_new(None);
    let mut g = AT.lock().await;
    if let Some((at, ok)) = *g
        && at.elapsed() < Duration::from_secs(if ok { 60 } else { 5 })
    {
        return ok;
    }
    crate::setup::refresh_path();
    let mut cmd = tokio::process::Command::new("gh");
    cmd.args(["auth", "token", "--hostname", "github.com"])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let ok = match tokio::time::timeout(Duration::from_secs(5), cmd.status()).await {
        Ok(Ok(status)) => status.success(),
        // Preserve the last known connection when a credential store is slow.
        Err(_) => return g.as_ref().is_some_and(|(_, ok)| *ok),
        Ok(Err(_)) => false,
    };
    *g = Some((Instant::now(), ok));
    ok
}
