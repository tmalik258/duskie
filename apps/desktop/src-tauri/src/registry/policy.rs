//! Fail closed before opening a target and for every descendant.
use super::*;

pub fn path(input: &str) -> R<String> {
    let (root, rest) = input
        .split_once('\\')
        .ok_or("Use HKCU or HKLM followed by a key path.")?;
    let hive = match root.to_ascii_uppercase().as_str() {
        "HKCU" | "HKEY_CURRENT_USER" => "HKCU",
        "HKLM" | "HKEY_LOCAL_MACHINE" => "HKLM",
        _ => return Err("Only this user and this PC are supported.".into()),
    };
    if rest.len() > 480 || rest.split('\\').any(|s| !component(s)) {
        return Err("Use a complete, unambiguous local key path.".into());
    }
    let p = format!("{hive}\\{rest}");
    check(&p, None, false)?;
    Ok(p)
}

fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && s.trim() == s
        && !matches!(s, "." | "..")
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b" ._-(){}".contains(&c))
}

pub fn service(path: &str) -> bool {
    path.to_ascii_lowercase()
        .starts_with(r"hklm\system\currentcontrolset\services\")
}
pub fn check(path: &str, name: Option<&str>, write: bool) -> R<()> {
    if name.is_some_and(|n| !n.is_empty() && !component(n)) {
        return Err("Unsupported value name. Nothing was read or changed.".into());
    }
    let p = path.to_ascii_lowercase();
    let n = name.unwrap_or("").to_ascii_lowercase();
    let text = format!("{p}\\{n}");
    let flat: String = text.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if [
        "password",
        "passwd",
        "credential",
        "secret",
        "privatekey",
        "authentication",
        "autologon",
        "logonuser",
        "vault",
        "token",
        "cookie",
        "apikey",
        "identity",
        "keyring",
        "crypto",
        "passkey",
        "sessionid",
        "oauth",
        "accounts",
        "connectionstring",
        "productkey",
        "digitalproductid",
        "accesskey",
        "machineguid",
        "licensekey",
        "winlogon",
        "protecteddat",
        "securityproviders",
        "keychain",
        "dpapi",
        "securitypackages",
        "storedidentities",
        "internetsettings",
        "userassist",
    ]
    .iter()
    .any(|s| flat.contains(s))
        || text.split('\\').any(|s| {
            matches!(
                s,
                "sam"
                    | "security"
                    | "lsa"
                    | "secrets"
                    | "auth"
                    | "ngc"
                    | "policymanager"
                    | "psm"
                    | "credentials"
                    | "pwd"
                    | "keys"
                    | "pin"
                    | "pass"
                    | "profiles"
            )
        })
    {
        return Err("Credentials, authentication data and private stores are blocked.".into());
    }
    let user = p.starts_with("hkcu\\");
    let prefs = p.starts_with(r"hkcu\control panel\")
        || p.starts_with(r"hkcu\software\")
        || p.starts_with(r"hklm\software\");
    let system = p.starts_with(r"hklm\system\currentcontrolset\");
    if !prefs && !system {
        return Err("This area is outside the supported Windows settings.".into());
    }
    if !write {
        return Ok(());
    }
    if service(&p) {
        let key = p
            .strip_prefix(r"hklm\system\currentcontrolset\services\")
            .unwrap_or("");
        if !matches!(
            (key, n.as_str()),
            (
                r"tcpip\parameters",
                "defaultttl" | "keepalivetime" | "keepaliveinterval"
            ) | (
                r"dnscache\parameters",
                "maxcachettl" | "maxnegativecachettl"
            ) | (r"lanmanserver\parameters", "autodisconnect")
                | (r"w32time\timeproviders\ntpclient", "specialpollinterval")
        ) || name.is_none()
        {
            return Err("Only reviewed service and driver tuning parameters are writable. Startup, executable, boot and protection settings stay locked.".into());
        }
        return Ok(());
    }
    let blocked = [
        "defender",
        "antivirus",
        "firewall",
        "security",
        "secureboot",
        "recovery",
        "safeboot",
        "bitlocker",
        "bootconfiguration",
        "policies",
        "policy",
        "shellservice",
        "shellex",
        "startup",
        "currentversionrun",
        "runonce",
        "imagefileexecutionoptions",
        "silentprocessexit",
        "appinit",
        "winsock",
        "autorun",
        "debugger",
        "powershell",
        "environment",
        "schedule",
        "groupolicy",
        "smartscreen",
        "windowsupdate",
        "windowsnt",
        "screensave",
        "exefile",
        "commandprocessor",
        "appcompat",
        "trusted",
        "credential",
        "accesscontrol",
        "windowssecurity",
        "systemrestore",
        "deviceguard",
        "executionpolicy",
        "scripting",
        "installer",
        "wow6432node",
        "activation",
        "uninstall",
        "shellfolders",
        "loadapp",
        "openwith",
        "fileassociation",
        "wintrust",
        "eventlog",
        "elevation",
        "logonscript",
    ];
    if !prefs
        || blocked.iter().any(|s| flat.contains(s))
        || text.split('\\').any(|s| {
            matches!(
                s,
                "classes"
                    | "clsid"
                    | "shell"
                    | "command"
                    | "run"
                    | "load"
                    | "dll"
                    | "app paths"
                    | "extensions"
                    | "drivers"
                    | "services"
                    | "boot"
                    | "bcd"
                    | "addins"
                    | "plugins"
                    | "protocols"
                    | "handlers"
                    | "startupapproved"
                    | "system"
                    | "debug"
                    | "windows script host"
            )
        })
    {
        return Err("Protected Windows, startup and security settings are read-only.".into());
    }
    let parts: Vec<_> = p.split('\\').collect();
    if parts.len() < 3 {
        return Err("Choose an individual settings key.".into());
    }
    if parts[1] == "control panel" {
        if !user
            || !matches!(
                parts[2],
                "desktop" | "mouse" | "keyboard" | "colors" | "international"
            )
            || name.is_none()
        {
            return Err("Only individual desktop preferences are writable here.".into());
        }
    } else if parts[2] == "microsoft" {
        let tail = parts[3..].join("\\");
        if !user
            || name.is_none()
            || !matches!(
                tail.as_str(),
                r"windows\currentversion\themes\personalize"
                    | r"windows\currentversion\explorer\advanced"
                    | r"windows\dwm"
                    | r"windows\currentversion\explorer\accent"
            )
        {
            return Err(
                "This Microsoft setting is read-only. Choose an Explorer or appearance preference."
                    .into(),
            );
        }
    } else if parts.len() < 4 && parts[2] != "duskie" {
        return Err("Choose an app preference below its vendor key.".into());
    }
    Ok(())
}

pub fn effect(path: &str, name: &str) -> String {
    let n = name.to_ascii_lowercase();
    if service(path) {
        let impact = match n.as_str() {
            "defaultttl" => {
                "Changes the hop limit of outgoing IPv4 packets. Low values can disrupt connectivity."
            }
            "keepalivetime" | "keepaliveinterval" => {
                "Changes TCP keepalive timing in milliseconds. This can interrupt idle connections."
            }
            "maxcachettl" | "maxnegativecachettl" => {
                "Changes DNS caching in seconds. Stale or failed lookups may last longer."
            }
            "autodisconnect" => "Changes the timeout for idle shared file connections in minutes.",
            "specialpollinterval" => {
                "Changes the Windows Time polling interval in seconds. Inaccurate time can disrupt apps."
            }
            _ => "Inspect the service configuration locally. Unsupported changes are blocked.",
        };
        return format!(
            "{} · {impact} Restart Windows to apply. Restore the backup and restart to revert.",
            path.split('\\').nth(4).unwrap_or("Service")
        );
    }
    match n.as_str(){
        "hidefileext"=>"Explorer hides known file extensions at 1 and shows them at 0. Reopen Explorer to refresh.",
        "hidden"=>"Explorer shows hidden files at 1 and hides them at 2. Refresh Explorer.",
        "appsuselighttheme"=>"Windows apps use light mode at 1 and dark mode at 0. Reopen apps to refresh.",
        "systemuseslighttheme"=>"Windows uses a light taskbar at 1 and a dark taskbar at 0. Sign out if needed.",
        "showsecondsinsystemclock"=>"Controls seconds in the taskbar clock on supported Windows versions.",
        "menushowdelay"=>"Sets the menu opening delay in milliseconds. Sign out to apply.",
        _=>"The owning app may need a restart. Removing preferences can reset behavior. Restore this backup from Registry history to revert."
    }.into()
}

pub fn validate_data(path: &str, name: &str, v: &Data) -> R<()> {
    check(path, Some(name), true)?;
    if matches!(v.kind, 1 | 2 | 7) {
        let text = v.show().to_ascii_lowercase();
        if [
            "password=",
            "bearer ",
            "token=",
            "private key",
            "apikey=",
            "client_secret",
            "authorization:",
        ]
        .iter()
        .any(|v| text.contains(v))
        {
            return Err("Sensitive data blocked.".into());
        }
    }
    if service(path) {
        let num = v.number().ok_or("This tuning setting requires a DWORD.")?;
        let range = match name.to_ascii_lowercase().as_str() {
            "defaultttl" => 32..=255,
            "keepalivetime" => 60000..=86400000,
            "keepaliveinterval" => 1000..=60000,
            "autodisconnect" => 1..=1440,
            "specialpollinterval" => 900..=604800,
            _ => 0..=86400,
        };
        if !range.contains(&num) {
            return Err(format!(
                "Use a value between {} and {}.",
                range.start(),
                range.end()
            ));
        }
    }
    Ok(())
}
