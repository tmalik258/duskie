//! Transient delivery context. No keystrokes, window titles or call content.
use crate::state::{AppState, lock};
use std::{
    collections::HashMap,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

#[cfg(windows)]
mod desktop;

const PAUSE: Duration = Duration::from_secs(15);
const CALL_TTL: Duration = Duration::from_secs(16);

#[derive(Default)]
pub struct Signals {
    work: Work,
    calls: HashMap<String, Instant>,
}

#[derive(Default)]
struct Work {
    app: String,
    samples: u16,
    last: Option<Instant>,
    since: Option<Instant>,
    busy: bool,
}

impl Work {
    fn active(&self, now: Instant) -> bool {
        self.busy && self.last.is_some_and(|t| now.duration_since(t) < PAUSE)
    }

    fn sample(&mut self, now: Instant, exe: &str, keys: u32, clicks: u32, drag: bool) {
        if exe.is_empty()
            || (self.app != exe && !self.active(now))
            || self.last.is_some_and(|t| now.duration_since(t) >= PAUSE)
        {
            *self = Self {
                app: exe.into(),
                ..Self::default()
            };
        }
        if exe.is_empty() {
            return;
        }
        if self.app != exe {
            self.app = exe.to_owned();
        }
        // Require activity in multiple distinct seconds. A lone click, pointer
        // drift and wheel events never start work or extend a pause.
        let design = matches!(
            exe,
            "figma.exe"
                | "photoshop.exe"
                | "illustrator.exe"
                | "blender.exe"
                | "inkscape.exe"
                | "krita.exe"
        );
        let editor = matches!(
            exe,
            "code.exe"
                | "cursor.exe"
                | "devenv.exe"
                | "idea64.exe"
                | "pycharm64.exe"
                | "notepad++.exe"
                | "winword.exe"
        );
        let meaningful =
            keys >= 2 || (editor && keys > 0) || clicks >= 3 || (drag && (design || clicks > 0));
        self.samples = (self.samples << 1) | u16::from(meaningful);
        if !meaningful {
            return;
        }
        if self
            .last
            .is_none_or(|t| now.duration_since(t) > Duration::from_secs(3))
        {
            self.since = Some(now);
            self.samples = 1;
        }
        self.last = Some(now);
        if self
            .since
            .is_some_and(|t| now.duration_since(t) >= Duration::from_secs(10))
            && (self.samples & 0x7ff).count_ones() >= 7
        {
            self.busy = true;
        }
    }
}

impl Signals {
    fn call(&mut self, now: Instant, id: String, joined: bool) {
        if joined {
            self.calls.insert(id, now);
        } else {
            self.calls.remove(&id);
        }
    }
    fn in_call(&mut self, now: Instant) -> bool {
        self.calls.retain(|_, t| now.duration_since(*t) < CALL_TTL);
        !self.calls.is_empty()
    }
}

pub fn browser_call(app: &AppHandle, p: &serde_json::Value) {
    let state = app.state::<AppState>();
    let Some(tab) = p["tab"].as_u64() else { return };
    let browser = p["browser"].as_str().unwrap_or_default();
    let enabled = {
        let s = lock(&state.settings);
        s.onboarded
            && s.sensor_enabled("browser")
            && !s.pause.is_active(chrono::Utc::now())
            && !crate::privacy::app_denied(browser, &s.deny_apps)
    };
    let id = format!("{browser}:{tab}");
    lock(&state.signals).call(Instant::now(), id, enabled && p["joined"] == true);
}

#[derive(Default, Clone, Copy)]
pub struct Context {
    pub paused: bool,
    pub focus: bool,
    pub call: bool,
    pub fullscreen: bool,
    pub work: bool,
    pub away: bool,
}
impl Context {
    pub fn current(app: &AppHandle) -> Self {
        let state = app.state::<AppState>();
        let now = Instant::now();
        let paused = crate::state::is_paused(app);
        let focus = crate::focus::active();
        let mut signals = lock(&state.signals);
        Self {
            paused,
            focus,
            call: signals.in_call(now),
            fullscreen: crate::island::fullscreen(),
            work: signals.work.active(now),
            away: state.away.load(Ordering::Relaxed),
        }
    }
    pub fn quiet(self) -> bool {
        self.focus || self.call || self.fullscreen
    }
    pub fn hold(self, urgent: bool) -> Option<&'static str> {
        if self.paused {
            Some("Paused")
        } else if self.away {
            Some("Away")
        } else if urgent {
            None
        } else if self.focus {
            Some("Focus")
        } else if self.call {
            Some("In a call")
        } else if self.fullscreen {
            Some("Fullscreen")
        } else if self.work {
            Some("Active work")
        } else {
            None
        }
    }
}

pub fn start(app: &AppHandle) {
    #[cfg(windows)]
    desktop::start(app.clone());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            let state = app.state::<AppState>();
            let enabled = {
                let s = lock(&state.settings);
                s.onboarded
                    && !s.pause.is_active(chrono::Utc::now())
                    && s.sensor_enabled("idle")
                    && s.sensor_enabled("window")
                    && !state.away.load(Ordering::Relaxed)
            };
            #[cfg(windows)]
            let (keys, clicks, drag) = desktop::sample(enabled);
            #[cfg(not(windows))]
            let (keys, clicks, drag) = (0, 0, false);
            let exe = if enabled && crate::timetrack::is_active(&app) {
                lock(&state.last_window)
                    .as_ref()
                    .and_then(|w| w["exe"].as_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase()
            } else {
                String::new()
            };
            lock(&state.signals)
                .work
                .sample(Instant::now(), &exe, keys, clicks, drag);
            crate::suggestions::release_waiting(&app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_needs_ten_seconds_and_pointer_drift_does_not_restart_the_pause() {
        let mut w = Work::default();
        let now = Instant::now();
        for i in 0..=10 {
            let t = now + Duration::from_secs(i);
            w.sample(t, "code.exe", 4, 0, false);
            assert_eq!(w.active(t), i == 10);
        }
        w.sample(now + Duration::from_secs(21), "code.exe", 0, 1, false);
        assert!(w.active(now + Duration::from_secs(24)));
        assert!(!w.active(now + Duration::from_secs(25)));
    }
    #[test]
    fn casual_browsing_does_not_trigger_a_hold_and_unknown_context_clears_work() {
        let mut w = Work::default();
        let now = Instant::now();
        for i in 0..20 {
            w.sample(now + Duration::from_secs(i), "chrome.exe", 0, 1, false);
        }
        assert!(!w.busy);
        for i in 20..32 {
            w.sample(now + Duration::from_secs(i), "figma.exe", 0, 0, true);
        }
        assert!(w.busy);
        w.sample(now + Duration::from_secs(33), "", 0, 0, false);
        assert!(!w.busy);
    }
    #[test]
    fn calls_expire_independently() {
        let mut s = Signals::default();
        let now = Instant::now();
        s.call(now, "tab".into(), true);
        s.call(now, "desktop".into(), true);
        s.call(now, "tab".into(), false);
        assert!(s.in_call(now));
        assert!(!s.in_call(now + CALL_TTL));
    }
    #[test]
    fn pause_wins_and_focus_keeps_holding_after_a_call() {
        let mut c = Context {
            paused: true,
            focus: true,
            call: true,
            work: true,
            ..Default::default()
        };
        assert_eq!(c.hold(true), Some("Paused"));
        c.paused = false;
        assert!(c.quiet());
        assert_eq!(c.hold(true), None);
        c.call = false;
        assert_eq!(c.hold(false), Some("Focus"));
        c.focus = false;
        assert!(!c.quiet());
        assert_eq!(c.hold(false), Some("Active work"));
        assert_eq!(Context::default().hold(false), None);
    }
}
