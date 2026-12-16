//! Windows-only input counters and local call evidence. Keyboard packets
//! are queried with RID_HEADER only. Never read scan codes or key identities.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicU32};
use windows::Win32::{
    System::{Com::*, Variant::VARIANT},
    UI::Accessibility::*,
};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Input::*, WindowsAndMessaging::*},
};

static ENABLED: AtomicBool = AtomicBool::new(false);
static KEY_EVENTS: AtomicU32 = AtomicU32::new(0);
static CLICKS: AtomicU32 = AtomicU32::new(0);
static DRAG: AtomicBool = AtomicBool::new(false);

pub fn sample(enabled: bool) -> (u32, u32, bool) {
    let previous = ENABLED.swap(enabled, Ordering::Relaxed);
    let keys = KEY_EVENTS.swap(0, Ordering::Relaxed);
    let clicks = CLICKS.swap(0, Ordering::Relaxed);
    let drag = DRAG.swap(false, Ordering::Relaxed);
    if !previous || !enabled {
        return (0, 0, false);
    }
    // Count pairs of press/release events, not idle pointer and wheel traffic.
    (keys / 2, clicks, drag)
}

pub fn start(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("input-counts".into())
        .spawn(input_loop);
    // Accessibility providers can block. Keep them off both the UI and
    // delivery threads. Old evidence expires even when a provider hangs.
    let _ = std::thread::Builder::new()
        .name("call-state".into())
        .spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            if let Ok(ui) =
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            {
                loop {
                    let state = app.state::<AppState>();
                    let deny = {
                        let s = lock(&state.settings);
                        (s.onboarded
                            && !s.pause.is_active(chrono::Utc::now())
                            && s.sensor_enabled("window")
                            && !state.away.load(Ordering::Relaxed))
                        .then(|| s.deny_apps.clone())
                    };
                    let started = Instant::now();
                    let joined = deny.is_some_and(|deny| native_call(&ui, &deny));
                    lock(&state.signals).call(started, "desktop".into(), joined);
                    std::thread::sleep(Duration::from_secs(5));
                }
            }
            CoUninitialize();
        });
}

fn input_loop() {
    // Message-only window on a dedicated thread. Use a built-in class and
    // process WM_INPUT in our message pump without a global keyboard hook.
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            windows_sys::core::w!("STATIC"),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        let devices = [2, 6].map(|usage| RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: usage,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        });
        if RegisterRawInputDevices(devices.as_ptr(), 2, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            DestroyWindow(hwnd);
            return;
        }
        let mut msg = MSG::default();
        let mut down = false;
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_INPUT && ENABLED.load(Ordering::Relaxed) {
                let h = msg.lParam as HRAWINPUT;
                let mut head = RAWINPUTHEADER::default();
                let hs = size_of::<RAWINPUTHEADER>() as u32;
                let mut len = hs;
                if GetRawInputData(h, RID_HEADER, (&raw mut head).cast(), &mut len, hs) == hs {
                    if head.dwType == RIM_TYPEKEYBOARD {
                        KEY_EVENTS.fetch_add(1, Ordering::Relaxed);
                    } else if head.dwType == RIM_TYPEMOUSE {
                        let mut packet = RAWINPUT::default();
                        len = size_of::<RAWINPUT>() as u32;
                        if GetRawInputData(h, RID_INPUT, (&raw mut packet).cast(), &mut len, hs)
                            == size_of::<RAWINPUT>() as u32
                        {
                            let mouse = packet.data.mouse;
                            let flags = u32::from(mouse.Anonymous.Anonymous.usButtonFlags);
                            if flags & (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN) != 0
                            {
                                CLICKS.fetch_add(1, Ordering::Relaxed);
                            }
                            if flags & RI_MOUSE_LEFT_BUTTON_DOWN != 0 {
                                down = true;
                            }
                            if flags & RI_MOUSE_LEFT_BUTTON_UP != 0 {
                                down = false;
                            }
                            if down && (mouse.lLastX != 0 || mouse.lLastY != 0) {
                                DRAG.store(true, Ordering::Relaxed);
                            }
                        }
                    }
                }
            } else if !ENABLED.load(Ordering::Relaxed) {
                down = false;
            }
            DispatchMessageW(&msg);
        }
        DestroyWindow(hwnd);
    }
}

fn leave_labels(exe: &str) -> &'static [&'static str] {
    match exe {
        "ms-teams.exe" | "teams.exe" => &["Leave call", "Hang up", "Leave meeting"],
        "zoom.exe" | "cpthost.exe" => &["Leave Meeting", "End Meeting"],
        "discord.exe" | "discordptb.exe" | "discordcanary.exe" => {
            &["Disconnect", "Disconnect from voice"]
        }
        "slack.exe" => &["Leave huddle", "Leave Huddle"],
        "whatsapp.exe" | "whatsapp.root.exe" => &["End call", "Hang up"],
        _ => &[],
    }
}

fn native_call(ui: &IUIAutomation, deny: &[String]) -> bool {
    use windows_sys::Win32::System::Threading::*;
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
        if unsafe { IsWindowVisible(hwnd) } != 0 {
            unsafe { &mut *(data as *mut Vec<HWND>) }.push(hwnd);
        }
        1
    }
    let mut windows: Vec<HWND> = vec![];
    unsafe {
        EnumWindows(Some(collect), (&raw mut windows) as LPARAM);
        for hwnd in windows {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                continue;
            }
            let mut path = [0u16; 512];
            let mut n = path.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut n);
            CloseHandle(process);
            if ok == 0 {
                continue;
            }
            let exe = String::from_utf16_lossy(&path[..n as usize])
                .rsplit('\\')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let labels = leave_labels(&exe);
            if labels.is_empty() || crate::privacy::app_denied(&exe, deny) {
                continue;
            }
            let Ok(root) = ui.ElementFromHandle(windows::Win32::Foundation::HWND(hwnd)) else {
                continue;
            };
            let Ok(button) = ui.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_ButtonControlTypeId.0),
            ) else {
                continue;
            };
            for label in labels {
                let Ok(name) =
                    ui.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(*label))
                else {
                    continue;
                };
                let Ok(cond) = ui.CreateAndCondition(&button, &name) else {
                    continue;
                };
                if let Ok(control) = root.FindFirst(TreeScope_Descendants, &cond)
                    && control.CurrentIsOffscreen().is_ok_and(|v| !v.as_bool())
                    && control.CurrentIsEnabled().is_ok_and(|v| v.as_bool())
                {
                    return true;
                }
            }
        }
    }
    false
}
