//! Voice in the app: "Duskie" opens Ask mode and shows what you say
//! as you say it; when you stop, the question goes to the AI and the answer
//! is read aloud with Supertonic. Speech models are prefetched at build/dev into
//! resources, copied into app data on launch, and only downloaded from GitHub
//! when still missing (the voice first). The assistant stays on "Preparing voice"
//! until the voice can speak; then welcome opens and greets. The microphone stops
//! whenever voice is off or Duskie is paused.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use chrono::Utc;
use duskie_core::MascotEvent;
use duskie_core::settings::VoiceSettings;
use duskie_voice::text::strip_wake;
use duskie_voice::{Control, Heard, Listener, ListenerConfig, Speaker, SpeechEvent, models};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::ask;
use crate::mascot;
use crate::state::{AppState, lock};

pub const STATE_EVENT: &str = "voice://state";
pub const HEARD_EVENT: &str = "voice://heard";
pub const DOWNLOAD_EVENT: &str = "voice://download";

pub const WELCOME_EVENT: &str = "voice://welcome";

/// What Duskie says on each welcome step (Welcome, Your AI, Connect,
/// Tools, Extras), and what the step shows, word by word as it is heard.
/// Punctuation is the direction: the voice lifts on "!" and "?" and
/// breathes at commas.
pub const WELCOME_LINES: [&str; 5] = [
    "Hey, I'm Duskie. I live up here with you on this PC. I notice things, I help when you want, and I stay put: nothing leaves this machine, and I wait for your okay.",
    "First, how I think. If you want everything to stay on this PC, you can run a local model, only if your machine is up for it. Or use Claude Code or Codex with the plan you already have. You can use any of them, or all three, and set the order I try.",
    "Now, your world. Connect your calendar, your mail and the tools you use, and I'll start noticing what matters.",
    "A few small helpers make me sharper. Install the ones you want, and I'll wait while they finish.",
    "Welcome aboard. Say Duskie whenever you need me. Do Not Disturb is on so Windows stays quiet and alerts show once up here. Launch on login is already on, so I'm here when you sit down.",
];

/// When each sentence of the welcome line sounds, in Unix milliseconds, so
/// the UI can show the words as they are heard.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WelcomeSpeech {
    /// The step being spoken, and every step's line.
    pub step: u32,
    pub lines: [&'static str; 5],
    pub script: &'static str,
    pub pieces: Vec<SpokenPiece>,
    /// When the last word stops sounding; known once everything is queued.
    pub ends_at: Option<u64>,
    /// Nothing will be heard (no speakers, or the voice failed): the UI
    /// paces the words itself.
    pub silent: bool,
    /// Speech was asked for and is on its way (the model may still be
    /// loading): the UI waits for it instead of pacing the words itself.
    pub pending: bool,
    #[serde(skip)]
    key: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpokenPiece {
    pub text: String,
    pub starts_at: u64,
    pub ms: u64,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// What the runtime was built from; a change rebuilds it.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    /// Whether the wake word (passive listening) is enabled.
    wake_word: bool,
    interrupt: bool,
    voice: String,
    speed: f32,
    /// The assistant's name: "hey <name>" wakes it, so a rename rebuilds.
    name: String,
    /// The microphone opens only once onboarding is done; until then
    /// Duskie speaks the welcome but never listens.
    listen: bool,
    speak: bool,
    /// What was learned from your voice (JSON), if you taught it.
    profile: Option<String>,
}

struct Runtime {
    key: Key,
    listener: Option<Listener>,
    speaker: Option<Speaker>,
}

pub struct Voice {
    pub models: PathBuf,
    runtime: Mutex<Option<Runtime>>,
    /// Speaker kept alive for welcome / say when full voice is not on yet.
    greeter: Mutex<Option<Speaker>>,
    /// A rebuild is running (loading models takes a moment).
    starting: AtomicBool,
    downloading: AtomicBool,
    cancel_download: AtomicBool,
    /// Ask mode was opened by the wake word, so it closes again if nothing
    /// was said.
    opened_by_voice: AtomicBool,
    /// Listening because the user pressed to talk, not because a wake
    /// phrase was heard; short answers are taken as said.
    pushed: AtomicBool,
    /// Spoken the first-run welcome line once this process.
    welcome_greeted: AtomicBool,
    /// Welcome opened before the voice was ready; greet after download.
    pending_welcome_greet: AtomicBool,
    /// The chat being read aloud and its utterance.
    speaking: Mutex<Option<(String, u64)>>,
    /// The chat whose question was spoken. Only its answer reopens the mic.
    asked_by_voice: Mutex<Option<String>>,
    /// When a key was last pressed in Ask (ms since the epoch), and whether
    /// its input has text. Either keeps the mic closed after an answer.
    typed_at: AtomicU64,
    input_has_text: AtomicBool,
    /// Counts partial words heard, so a follow-up that hears nothing ends.
    words_heard: AtomicU64,
    /// The first-run welcome line as it is being heard.
    welcome: Mutex<WelcomeSpeech>,
    /// A suggestion read aloud, waiting for a spoken choice: its id and
    /// option labels.
    choosing: Mutex<Option<(String, Vec<String>)>>,
    /// The suggestion whose details were read or are queued to be read.
    detailed: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
}

impl Voice {
    pub fn new(models: PathBuf) -> Self {
        Self {
            models,
            runtime: Mutex::default(),
            greeter: Mutex::default(),
            starting: AtomicBool::new(false),
            downloading: AtomicBool::new(false),
            cancel_download: AtomicBool::new(false),
            opened_by_voice: AtomicBool::new(false),
            pushed: AtomicBool::new(false),
            welcome_greeted: AtomicBool::new(false),
            pending_welcome_greet: AtomicBool::new(false),
            speaking: Mutex::default(),
            asked_by_voice: Mutex::default(),
            typed_at: AtomicU64::new(0),
            input_has_text: AtomicBool::new(false),
            words_heard: AtomicU64::new(0),
            welcome: Mutex::new(WelcomeSpeech {
                lines: WELCOME_LINES,
                script: WELCOME_LINES[0],
                ..Default::default()
            }),
            choosing: Mutex::default(),
            detailed: Mutex::default(),
            last_error: Mutex::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub id: &'static str,
    pub label: &'static str,
    pub size: u64,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    pub models: Vec<ModelStatus>,
    pub missing_bytes: u64,
    pub downloading: bool,
    /// The microphone is open and waiting for the wake word or a question.
    pub listening: bool,
    pub error: Option<String>,
    pub voices: Vec<VoiceOption>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceOption {
    pub id: &'static str,
    pub label: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HeardPayload {
    text: String,
    #[serde(rename = "final")]
    done: bool,
    /// The words have settled for a moment; an answer may start early.
    pause: bool,
    /// Ask mode was opened by the wake word.
    by_voice: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadPayload {
    label: &'static str,
    done: u64,
    total: u64,
    finished: bool,
    error: Option<String>,
}

fn voice(app: &AppHandle) -> &Voice {
    &app.state::<AppState>().inner().voice
}

pub fn status(app: &AppHandle) -> VoiceStatus {
    let v = voice(app);
    VoiceStatus {
        models: models::MODELS
            .iter()
            .map(|m| ModelStatus {
                id: m.id,
                label: m.label,
                size: m.size,
                installed: m.installed(&v.models),
            })
            .collect(),
        missing_bytes: models::missing_bytes(&v.models),
        downloading: v.downloading.load(Ordering::SeqCst),
        listening: lock(&v.runtime)
            .as_ref()
            .is_some_and(|r| r.listener.is_some()),
        error: lock(&v.last_error).clone(),
        voices: duskie_voice::VOICES
            .iter()
            .map(|(id, label, _)| VoiceOption { id, label })
            .collect(),
    }
}

fn emit_state(app: &AppHandle) {
    let _ = app.emit(STATE_EVENT, status(app));
}

/// Starts, rebuilds or stops the voice runtime to match settings and pause.
pub fn refresh(app: &AppHandle) {
    let (settings, paused, onboarded, name) = {
        let state = app.state::<AppState>();
        let s = lock(&state.settings);
        (
            s.voice.clone(),
            s.pause.is_active(Utc::now()),
            s.onboarded,
            s.assistant_name.clone(),
        )
    };
    duskie_voice::text::set_name(&name);
    duskie_voice::text::set_name_aliases(&name_aliases_from_fixes(&settings.fixes));
    let v = voice(app);
    if paused {
        v.pushed.store(false, Ordering::SeqCst);
    }
    let listen = onboarded
        && settings.enabled
        && (settings.wake_word || v.pushed.load(Ordering::SeqCst))
        && models::all_installed(&v.models);
    let speak = settings.enabled
        && (settings.speak_answers || settings.speak_suggestions)
        && models::VOICE.installed(&v.models);
    if paused || (!listen && !speak) {
        let old = lock(&v.runtime).take();
        if old.is_some() {
            std::thread::spawn(move || drop(old));
        }
        if !speak || paused {
            let old = lock(&v.greeter).take();
            if old.is_some() {
                std::thread::spawn(move || drop(old));
            }
        }
        emit_state(app);
        return;
    }
    start_echo_guard(app);
    let key = Key {
        wake_word: settings.wake_word,
        interrupt: settings.interrupt,
        voice: settings.voice.clone(),
        speed: settings.speed,
        name: name.clone(),
        listen,
        speak,
        profile: crate::voice_enroll::profile(&v.models, &name, settings.only_me)
            .map(|p| p.to_json()),
    };
    if lock(&v.runtime).as_ref().is_some_and(|r| r.key == key) {
        return;
    }
    if v.starting.swap(true, Ordering::SeqCst) {
        return;
    }
    // A push-to-talk turn has finished. Release the mic while keeping the
    // existing speaker, which may already be starting the answer.
    if !listen {
        let removed = {
            let mut runtime = lock(&v.runtime);
            runtime.as_mut().and_then(|r| {
                let mut existing = r.key.clone();
                existing.listen = false;
                if existing != key {
                    return None;
                }
                r.key.listen = false;
                r.listener.take()
            })
        };
        if let Some(listener) = removed {
            std::thread::spawn(move || drop(listener));
            v.starting.store(false, Ordering::SeqCst);
            emit_state(app);
            return;
        }
    }
    let app = app.clone();
    // Only the voice or speed changed: swap the speaker and keep the
    // microphone listening. The old voice answers until the new one loads.
    let same_ears = lock(&v.runtime).as_ref().is_some_and(|r| {
        r.key.wake_word == key.wake_word
            && r.key.interrupt == key.interrupt
            && r.key.listen == key.listen
            && r.key.name == key.name
            && r.key.profile == key.profile
    });
    if same_ears && key.speak {
        std::thread::spawn(move || {
            let v = voice(&app);
            match Speaker::start_with_events(
                &v.models,
                &settings.voice,
                settings.speed,
                Some(speech_events(&app)),
            ) {
                Ok(speaker) => {
                    let old = lock(&v.runtime).as_mut().and_then(|r| {
                        r.key = key;
                        r.speaker.replace(speaker)
                    });
                    drop(old);
                }
                Err(e) => log::warn!("voice swap: {e}"),
            }
            v.starting.store(false, Ordering::SeqCst);
            emit_state(&app);
            refresh(&app);
        });
        return;
    }
    std::thread::spawn(move || {
        // Stop the old one first so the microphone is free.
        let old = lock(&voice(&app).runtime).take();
        drop(old);
        // Full runtime owns the speakers from now on. The welcome greeter
        // goes once it is quiet, so a line being said is not cut off.
        if let Some(greeter) = lock(&voice(&app).greeter).take() {
            std::thread::spawn(move || {
                let started = std::time::Instant::now();
                while greeter.busy() && started.elapsed() < MAX_SPEECH {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                drop(greeter);
            });
        }
        let runtime = build(&app, key, &settings);
        let v = voice(&app);
        {
            let mut current = lock(&v.runtime);
            *current = Some(runtime);
            if v.pushed.load(Ordering::SeqCst)
                && let Some(listener) = current.as_ref().and_then(|r| r.listener.as_ref())
            {
                listener.send(Control::ListenNow);
            }
        }
        v.starting.store(false, Ordering::SeqCst);
        emit_state(&app);
        // Settings may have changed while loading.
        refresh(&app);
    });
}

/// True while Duskie's voice plays, false when it stops.
pub const SPEAKING_EVENT: &str = "voice://speaking";
/// A piece of speech with when it starts and how long it lasts, for captions.
pub const SAYING_EVENT: &str = "voice://saying";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SayingPiece {
    text: String,
    starts_in_ms: u64,
    ms: u64,
}
/// How often the echo guard checks whether Duskie is speaking.
const ECHO_CHECK: std::time::Duration = std::time::Duration::from_millis(50);
/// The room still rings a moment after the speakers go quiet.
const ECHO_TAIL: std::time::Duration = std::time::Duration::from_millis(400);

/// Keeps the microphone deaf while Duskie's own voice plays, so a line
/// like "just say Duskie" never wakes it, and while you teach it your
/// voice. Starts on the first use of voice.
/// Only changes are sent (and the current state to a newly built listener):
/// a push to talk right after speaking unmutes and must stay unmuted.
fn start_echo_guard(app: &AppHandle) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("duskie-echo-guard".into())
        .spawn(move || {
            let mut quiet_since: Option<std::time::Instant> = None;
            // The listener told last, and what it was told.
            let mut told: Option<(usize, bool, bool)> = None;
            // What the island was told about Duskie talking.
            let mut said_speaking = false;
            loop {
                std::thread::sleep(ECHO_CHECK);
                let v = voice(&app);
                // Answering covers the synth gap before samples hit the queue;
                // without it a short "Yes." can be cancelled by wake/barge
                // while TTS is still working, and nothing is heard.
                let answering = lock(&v.speaking).is_some();
                let talking = answering
                    || lock(&v.greeter).as_ref().is_some_and(Speaker::busy)
                    || lock(&v.runtime)
                        .as_ref()
                        .and_then(|r| r.speaker.as_ref())
                        .is_some_and(Speaker::busy);
                if talking != said_speaking {
                    said_speaking = talking;
                    // The mascot talks along.
                    let _ = app.emit(SPEAKING_EVENT, talking);
                }
                let greeting = lock(&v.greeter).as_ref().is_some_and(Speaker::busy);
                // Teaching your voice records from the same mic: the takes
                // say "Duskie" and must not wake it.
                let teaching = crate::voice_enroll::busy(&app);
                let runtime = lock(&v.runtime);
                let Some(listener) = runtime.as_ref().and_then(|r| r.listener.as_ref()) else {
                    told = None;
                    continue;
                };
                let speaking = answering
                    || greeting
                    || runtime
                        .as_ref()
                        .and_then(|r| r.speaker.as_ref())
                        .is_some_and(Speaker::busy);
                let muted = if teaching {
                    true
                } else if speaking {
                    quiet_since = None;
                    true
                } else {
                    let since = *quiet_since.get_or_insert_with(std::time::Instant::now);
                    since.elapsed() < ECHO_TAIL
                };
                let id = std::ptr::from_ref(listener) as usize;
                if told != Some((id, muted, teaching)) {
                    listener.send(Control::Mute(muted));
                    listener.send(Control::Pause(teaching));
                    told = Some((id, muted, teaching));
                }
            }
        })
    {
        STARTED.store(false, Ordering::SeqCst);
        log::warn!("could not start the echo guard thread: {error}");
    }
}

/// Copies shipped voice models from the install/resources tree into app data
/// when they are missing. Fast and offline; no network.
pub fn seed_from_bundle(app: &AppHandle) {
    let dest = &voice(app).models;
    let removed = models::remove_retired(dest);
    if removed > 0 {
        log::info!("voice: removed {removed} replaced model(s)");
    }
    let Some(src) = bundled_models(app) else {
        return;
    };
    for model in models::MODELS {
        if model.installed(dest) {
            continue;
        }
        let from = src.join(model.dir);
        if !from.is_dir() {
            continue;
        }
        let to = model.path(dest);
        match copy_dir(&from, &to) {
            Ok(()) => log::info!("voice: seeded {} from bundle", model.id),
            Err(e) => log::warn!("voice: could not seed {}: {e}", model.id),
        }
    }
}

fn bundled_models(app: &AppHandle) -> Option<std::path::PathBuf> {
    let bundled = app
        .path()
        .resource_dir()
        .ok()
        .map(|d| d.join("voice-models"));
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/voice-models");
    [bundled, Some(repo)]
        .into_iter()
        .flatten()
        .find(|p| p.is_dir())
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Seeds from bundle, then downloads if the voice is still missing. Opens welcome
/// once the voice can speak (used when onboarding is locked).

/// Speaks `text` with the live runtime speaker, or a short-lived greeter.
/// `started` gets the speaker and utterance ids before any
/// audio is made, so its events can be told apart. False if nothing will be
/// heard.
fn say_with(app: &AppHandle, text: &str, started: impl FnOnce(u64, u64)) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    let speak = |s: &Speaker| {
        let id = s.begin();
        started(s.id(), id);
        s.push(id, text);
        s.finish(id);
    };
    let v = voice(app);
    {
        let runtime = lock(&v.runtime);
        if let Some(s) = runtime.as_ref().and_then(|r| r.speaker.as_ref()) {
            speak(s);
            return true;
        }
    }
    if !models::VOICE.installed(&v.models) {
        return false;
    }
    start_echo_guard(app);
    let settings = lock(&app.state::<AppState>().settings).voice.clone();
    let mut greeter = lock(&v.greeter);
    if greeter.is_none() {
        match Speaker::start_with_events(
            &v.models,
            &settings.voice,
            settings.speed,
            Some(speech_events(app)),
        ) {
            Ok(s) => *greeter = Some(s),
            Err(e) => {
                log::warn!("voice greet: {e}");
                return false;
            }
        }
    }
    match greeter.as_ref() {
        Some(s) => {
            speak(s);
            true
        }
        None => false,
    }
}

/// Forwards what a speaker is saying to the welcome timeline, when it is
/// the welcome line.
fn speech_events(app: &AppHandle) -> duskie_voice::SpeechEvents {
    let app = app.clone();
    std::sync::Arc::new(move |event| {
        let v = voice(&app);
        // The first sound of an answer to a spoken question: how long after
        // the question ended.
        if let SpeechEvent::Piece {
            utterance,
            starts_in,
            ..
        } = &event
            && lock(&v.speaking)
                .as_ref()
                .is_some_and(|(_, u)| u == utterance)
            && let Some(ended) = lock(&SPEECH_ENDED).take()
        {
            let ms = (ended.elapsed() + *starts_in).as_millis() as u64;
            crate::timings::record(&app, crate::timings::SPEECH_TO_FIRST_SOUND, ms);
        }
        // TTS finished queueing this answer; samples may still be playing.
        // Clear so the echo guard can unmute once the speaker queue drains.
        if let SpeechEvent::End { utterance, .. } = &event {
            let mut sp = lock(&v.speaking);
            if sp.as_ref().is_some_and(|(_, u)| u == utterance) {
                sp.take();
            }
        }
        // Captions: every spoken piece, timed so the island can show a few
        // words at a time instead of the whole sentence at once.
        if let SpeechEvent::Piece {
            text,
            starts_in,
            length,
            ..
        } = &event
        {
            let _ = app.emit(
                SAYING_EVENT,
                SayingPiece {
                    text: text.clone(),
                    starts_in_ms: starts_in.as_millis() as u64,
                    ms: length.as_millis() as u64,
                },
            );
        }
        let mut w = lock(&v.welcome);
        match event {
            SpeechEvent::Piece {
                speaker,
                utterance,
                text,
                starts_in,
                length,
            } if w.key == Some((speaker, utterance)) => w.pieces.push(SpokenPiece {
                text,
                starts_at: now_ms() + starts_in.as_millis() as u64,
                ms: length.as_millis() as u64,
            }),
            SpeechEvent::End {
                speaker,
                utterance,
                ends_in,
            } if w.key == Some((speaker, utterance)) => {
                w.ends_at = Some(now_ms() + ends_in.as_millis() as u64);
                w.pending = false;
            }
            _ => return,
        }
        let _ = app.emit(WELCOME_EVENT, w.clone());
    })
}

/// The welcome line and when its words are heard.
pub fn welcome_speech(app: &AppHandle) -> WelcomeSpeech {
    lock(&voice(app).welcome).clone()
}

/// Speaks welcome step `step`, cutting off whatever was being said.
pub fn speak_welcome_step(app: &AppHandle, step: u32) {
    let step = step.min(WELCOME_LINES.len() as u32 - 1);
    let script = WELCOME_LINES[step as usize];
    let v = voice(app);
    let heard = say_with(app, script, |speaker, utterance| {
        let mut w = lock(&v.welcome);
        *w = WelcomeSpeech {
            step,
            lines: WELCOME_LINES,
            script,
            key: Some((speaker, utterance)),
            pending: true,
            ..Default::default()
        };
        let _ = app.emit(WELCOME_EVENT, w.clone());
    });
    if !heard {
        let mut w = lock(&v.welcome);
        *w = WelcomeSpeech {
            step,
            lines: WELCOME_LINES,
            script,
            silent: true,
            ..Default::default()
        };
        let _ = app.emit(WELCOME_EVENT, w.clone());
    }
}

/// Says a short line (e.g. "Done. Composio is connected.") right away.
pub fn say_now(app: &AppHandle, text: &str) {
    say_with(app, text, |_, _| {});
}

/// Speaks the first-run welcome once models are ready. Queues until the voice
/// finishes downloading if needed.
pub fn welcome_greet(app: &AppHandle) {
    {
        let state = app.state::<AppState>();
        let settings = lock(&state.settings);
        if settings.onboarded || !settings.voice.speak_answers {
            return;
        }
    }
    let v = voice(app);
    if !models::VOICE.installed(&v.models) {
        return;
    }
    if v.welcome_greeted.swap(true, Ordering::SeqCst) {
        v.pending_welcome_greet.store(false, Ordering::SeqCst);
        return;
    }
    v.pending_welcome_greet.store(false, Ordering::SeqCst);
    let step = lock(&app.state::<AppState>().settings).welcome_step;
    speak_welcome_step(app, step);
}

/// Turns voice on during onboarding so wake word and speaking work after setup.

fn build(app: &AppHandle, key: Key, settings: &VoiceSettings) -> Runtime {
    let v = voice(app);
    let mut errors = Vec::new();
    let speaker = if key.speak {
        match Speaker::start_with_events(
            &v.models,
            &settings.voice,
            settings.speed,
            Some(speech_events(app)),
        ) {
            Ok(s) => Some(s),
            Err(e) => {
                errors.push(format!("Speech: {e}"));
                None
            }
        }
    } else {
        None
    };
    let handle = app.clone();
    let listener = if !key.listen {
        None
    } else {
        match Listener::start(
            ListenerConfig {
                models: v.models.clone(),
                wake_word: settings.wake_word,
                interrupt: settings.interrupt,
                profile: key
                    .profile
                    .as_deref()
                    .and_then(duskie_voice::Profile::from_json),
            },
            move |heard| on_heard(&handle, heard),
        ) {
            Ok(l) => Some(l),
            Err(e) => {
                errors.push(format!("Microphone: {e}"));
                None
            }
        }
    };
    *lock(&v.last_error) = (!errors.is_empty()).then(|| errors.join(" "));
    if errors.is_empty() {
        log::info!("voice on (wake word: {})", settings.wake_word);
    } else {
        log::warn!("voice: {}", errors.join(" "));
    }
    Runtime {
        key,
        listener,
        speaker,
    }
}

/// Extra names from settings ("desky, desuki"), comma or newline separated.
fn name_aliases_from_fixes(fixes: &str) -> Vec<String> {
    fixes
        .split(['\n', ','])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Replaces extra names in `text` with the assistant name (whole words).
pub fn apply_fixes(text: &str, fixes: &str, name: &str) -> String {
    let display = {
        let n = name.trim();
        if n.is_empty() { "Duskie" } else { n }
    };
    let aliases: Vec<String> = name_aliases_from_fixes(fixes)
        .into_iter()
        .map(|a| a.to_lowercase())
        .filter(|a| !a.is_empty())
        .collect();
    if aliases.is_empty() {
        return text.to_owned();
    }
    let mut out = text.to_owned();
    for wrong in &aliases {
        let mut result = String::with_capacity(out.len());
        let lower = out.to_lowercase();
        // Lowercasing changed byte offsets (rare letters): leave it as heard.
        if lower.len() != out.len() {
            return out;
        }
        let mut i = 0;
        while let Some(at) = lower[i..].find(wrong.as_str()).map(|p| p + i) {
            let end = at + wrong.len();
            let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
            if edge(lower[..at].chars().next_back()) && edge(lower[end..].chars().next()) {
                result.push_str(&out[i..at]);
                result.push_str(display);
            } else {
                result.push_str(&out[i..end]);
            }
            i = end;
        }
        result.push_str(&out[i..]);
        out = result;
    }
    out
}

fn fixed(app: &AppHandle, text: String) -> String {
    let state = app.state::<AppState>();
    let s = lock(&state.settings);
    apply_fixes(&text, &s.voice.fixes, &s.assistant_name)
}

fn on_heard(app: &AppHandle, heard: Heard) {
    let v = voice(app);
    match heard {
        Heard::Wake => {
            if lock(&v.choosing).is_some() {
                // Listening for a choice, not a question: Ask stays closed,
                // and the voice goes on until a choice is really heard.
                mascot::dispatch(app, MascotEvent::ListenStart);
                return;
            }
            // Talking over an answer stops it.
            stop_speaking(app);
            // Load the model while the question is still being spoken.
            crate::ai::warm_up(app);
            // The island listens in its compact shape; Ask opens only when
            // the answer starts coming in.
            if !ask::is_open(app) {
                v.opened_by_voice.store(true, Ordering::SeqCst);
            }
            mascot::dispatch(app, MascotEvent::ListenStart);
            emit_heard(app, String::new(), false);
        }
        Heard::Partial(text) => {
            let text = fixed(app, strip_wake(&text));
            if !text.trim().is_empty() {
                v.words_heard.fetch_add(1, Ordering::SeqCst);
            }
            emit_heard(app, text, false);
        }
        // A choice ("open", "not now") is taken when it is final.
        Heard::Pause(text) if lock(&v.choosing).is_none() => {
            let text = fixed(app, strip_wake(&text));
            if duskie_voice::text::looks_like_request(&text) {
                emit_pause(app, text);
            }
        }
        Heard::Pause(_) => {}
        Heard::Final(text) => {
            let mut text = fixed(app, strip_wake(&text));
            let pushed = v.pushed.swap(false, Ordering::SeqCst);
            let choosing = lock(&v.choosing).take();
            if let Some((id, labels)) = choosing {
                let choice = pick_spoken_choice(&text, &labels);
                mascot::dispatch(app, MascotEvent::Cancelled);
                // Clears what showed as heard; an empty answer asks nothing.
                emit_heard(app, String::new(), true);
                let result = match choice {
                    Choice::Option(i) => {
                        stop_speaking(app);
                        restore_interrupt(app);
                        crate::suggestions::choose_by_voice(app, &id, i)
                    }
                    Choice::Dismiss => {
                        stop_speaking(app);
                        restore_interrupt(app);
                        crate::suggestions::dismiss(app, &id, "voice")
                    }
                    // Probably talk in the room: ignore it and keep waiting.
                    Choice::Unclear => {
                        keep_waiting(app, id, labels);
                        Ok(())
                    }
                };
                if let Err(err) = result {
                    log::debug!("spoken choice ignored: {err}");
                }
                return;
            }
            // A wake on a stray sound turns noise into a word or two
            // ("byzant mixed"); that is not a question, so go back to rest.
            if !pushed && !text.is_empty() && !duskie_voice::text::looks_like_request(&text) {
                log::debug!("voice: ignored {text:?}");
                text.clear();
            }
            // "That's all" or "thanks Duskie" ends a conversation quietly.
            if pushed && ends_conversation(&text) {
                text.clear();
            }
            mascot::dispatch(app, MascotEvent::Cancelled);
            let ended = (!text.is_empty()).then(std::time::Instant::now);
            *lock(&SPEECH_ENDED) = ended;
            *lock(&WORDS_FROM) = ended;
            emit_heard(app, text, true);
            v.opened_by_voice.store(false, Ordering::SeqCst);
            if pushed {
                let app = app.clone();
                std::thread::spawn(move || refresh(&app));
            }
        }
        Heard::Error(err) => {
            *lock(&v.last_error) = Some(err);
            v.pushed.store(false, Ordering::SeqCst);
            mascot::dispatch(app, MascotEvent::Cancelled);
            // Whatever was showing as heard goes away.
            emit_heard(app, String::new(), true);
            v.opened_by_voice.store(false, Ordering::SeqCst);
            // This runs on the listener thread, which cannot join itself.
            let app = app.clone();
            std::thread::spawn(move || {
                let old = lock(&voice(&app).runtime).take();
                drop(old);
                emit_state(&app);
                // Start the microphone again (a headset unplugged, the PC
                // woke up); if it is really gone, the error stays shown.
                std::thread::sleep(std::time::Duration::from_secs(2));
                refresh(&app);
            });
        }
    }
}

fn emit_heard(app: &AppHandle, text: String, done: bool) {
    let by_voice = voice(app).opened_by_voice.load(Ordering::SeqCst);
    let _ = app.emit(
        HEARD_EVENT,
        HeardPayload {
            text,
            done,
            pause: false,
            by_voice,
        },
    );
}

/// When the last spoken question ended, until its answer is first heard.
static SPEECH_ENDED: Mutex<Option<std::time::Instant>> = Mutex::new(None);
/// The same moment, kept until the answer's first words arrive.
static WORDS_FROM: Mutex<Option<std::time::Instant>> = Mutex::new(None);

fn emit_pause(app: &AppHandle, text: String) {
    let by_voice = voice(app).opened_by_voice.load(Ordering::SeqCst);
    let _ = app.emit(
        HEARD_EVENT,
        HeardPayload {
            text,
            done: false,
            pause: true,
            by_voice,
        },
    );
}

/// Push to talk from Ask mode: listen now, no wake word needed.
pub fn listen(app: &AppHandle) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let settings = lock(&state.settings);
        if !settings.voice.enabled || settings.pause.is_active(Utc::now()) || !settings.onboarded {
            return Err("Voice is unavailable. Check Settings > Voice.".into());
        }
    }
    let v = voice(app);
    if let Some(listener) = lock(&v.runtime).as_ref().and_then(|r| r.listener.as_ref()) {
        v.pushed.store(true, Ordering::SeqCst);
        listener.send(Control::ListenNow);
        return Ok(());
    }
    seed_from_bundle(app);
    if !models::all_installed(&v.models) {
        download(app)?;
        return Err(
            "Voice models are being prepared. Use the microphone again when they’re ready.".into(),
        );
    }
    v.pushed.store(true, Ordering::SeqCst);
    refresh(app);
    Ok(())
}

/// Stops listening and speaking (Esc, Stop).
pub fn stop(app: &AppHandle) {
    let v = voice(app);
    v.pushed.store(false, Ordering::SeqCst);
    if let Some(l) = lock(&v.runtime).as_ref().and_then(|r| r.listener.as_ref()) {
        l.send(Control::Cancel);
    }
    stop_speaking(app);
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || refresh(&handle));
    if mascot::current(app) == duskie_core::MascotState::Listening {
        mascot::dispatch(app, MascotEvent::Cancelled);
    }
}

fn stop_speaking(app: &AppHandle) {
    let v = voice(app);
    lock(&v.speaking).take();
    // So conversation follow-up does not reopen the mic after a barge/stop.
    lock(&v.asked_by_voice).take();
    if let Some(s) = lock(&v.runtime).as_ref().and_then(|r| r.speaker.as_ref()) {
        s.stop();
    }
    if let Some(s) = lock(&v.greeter).as_ref() {
        s.stop();
    }
}

/// Reads chat `id`'s answer aloud as it streams. False when voice is off.
pub fn begin_answer(app: &AppHandle, id: &str, by_voice: bool) -> bool {
    let v = voice(app);
    let Some(utterance) = lock(&v.runtime)
        .as_ref()
        .and_then(|r| r.speaker.as_ref())
        .map(Speaker::begin)
    else {
        return false;
    };
    *lock(&v.speaking) = Some((id.to_owned(), utterance));
    *lock(&v.asked_by_voice) = by_voice.then(|| id.to_owned());
    log::info!("voice: speaking answer {}", &id[..id.len().min(8)]);
    true
}

fn with_answer(app: &AppHandle, id: &str, f: impl FnOnce(&Speaker, u64)) {
    let v = voice(app);
    let Some((_, utterance)) = lock(&v.speaking).clone().filter(|(chat, _)| chat == id) else {
        return;
    };
    if let Some(s) = lock(&v.runtime).as_ref().and_then(|r| r.speaker.as_ref()) {
        f(s, utterance);
    }
}

pub fn answer_text(app: &AppHandle, id: &str, text: &str) {
    if !text.trim().is_empty()
        && lock(&voice(app).asked_by_voice).as_deref() == Some(id)
        && let Some(ended) = lock(&WORDS_FROM).take()
    {
        let ms = ended.elapsed().as_millis() as u64;
        crate::timings::record(app, crate::timings::SPEECH_TO_FIRST_WORD, ms);
    }
    with_answer(app, id, |s, u| s.push(u, text));
}

pub fn answer_done(app: &AppHandle, id: &str, error: Option<&str>) {
    let mut spoke = false;
    with_answer(app, id, |s, u| {
        if error.is_some() {
            s.push(u, "\nSorry, that did not work. The details are on screen.");
        }
        s.finish(u);
        spoke = true;
    });
    let (conversation, wait) = {
        let state = app.state::<AppState>();
        let s = lock(&state.settings);
        (s.voice.conversation, s.voice.reply_wait.clamp(3, 30))
    };
    // Keep listening only after a question that was spoken, never a typed one.
    let asked_by_voice = lock(&voice(app).asked_by_voice).as_deref() == Some(id);
    if spoke && conversation && asked_by_voice && error.is_none() {
        let (app, id) = (app.clone(), id.to_owned());
        // Listen for a reply once the answer has been read out, unless the
        // user moved on (Esc, typing, or another answer started). The compact
        // island answers without opening Ask, so Ask need not be open.
        listen_after_speaking(
            &app,
            move |app| {
                // speaking clears when TTS finishes queueing; asked_by_voice
                // lasts until a new answer or stop.
                !user_typing(app)
                    && lock(&voice(app).asked_by_voice).as_deref() == Some(id.as_str())
            },
            Some(std::time::Duration::from_secs(u64::from(wait))),
        );
    }
}

/// Waits for the speaker to go quiet (at most `MAX_SPEECH`), then starts
/// listening if `still_wanted` holds.
fn listen_after_speaking(
    app: &AppHandle,
    still_wanted: impl Fn(&AppHandle) -> bool + Send + 'static,
    give_up: Option<std::time::Duration>,
) {
    let app = app.clone();
    std::thread::spawn(move || {
        let busy = || {
            let v = voice(&app);
            // Wait through synth too, not only samples already in the queue.
            lock(&v.speaking).is_some()
                || lock(&v.runtime)
                    .as_ref()
                    .and_then(|r| r.speaker.as_ref())
                    .is_some_and(Speaker::busy)
        };
        wait_until_quiet(busy, QUIET_HOLD, MAX_SPEECH);
        if !still_wanted(&app) {
            return;
        }
        let v = voice(&app);
        let before = v.words_heard.load(Ordering::SeqCst);
        if listen(&app).is_err() {
            return;
        }
        let Some(wait) = give_up else { return };
        std::thread::sleep(wait);
        // Nothing said: stop listening instead of leaving the mic open.
        let silent = voice(&app).words_heard.load(Ordering::SeqCst) == before;
        if silent && mascot::current(&app) == duskie_core::MascotState::Listening {
            stop(&app);
        }
    });
}

/// A reply that closes the conversation instead of asking something.
fn ends_conversation(text: &str) -> bool {
    let t: String = text
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    const ENDS: &[&str] = &[
        "thats all",
        "that is all",
        "thanks",
        "thank you",
        "thanks duskie",
        "thank you duskie",
        "stop",
        "stop listening",
        "never mind",
        "nevermind",
        "no thanks",
        "nothing",
        "bye",
        "goodbye",
        "ok thanks",
        "okay thanks",
        "im done",
        "done",
    ];
    ENDS.contains(&t.as_str())
}

/// A key pressed in Ask this recently counts as typing.
const TYPING_GRACE_MS: u64 = 3000;

/// Ask's input changed. Typing keeps the mic closed after an answer.
pub fn note_typing(app: &AppHandle, has_text: bool) {
    let v = voice(app);
    v.typed_at.store(now_ms(), Ordering::SeqCst);
    v.input_has_text.store(has_text, Ordering::SeqCst);
}

fn user_typing(app: &AppHandle) -> bool {
    let v = voice(app);
    is_typing(
        v.input_has_text.load(Ordering::SeqCst),
        v.typed_at.load(Ordering::SeqCst),
        now_ms(),
    )
}

fn is_typing(has_text: bool, typed_at: u64, now: u64) -> bool {
    has_text || (typed_at > 0 && now.saturating_sub(typed_at) < TYPING_GRACE_MS)
}

const MAX_SPEECH: std::time::Duration = std::time::Duration::from_secs(90);
/// The speaker must stay silent this long before the mic opens, so a pause
/// between two sentences of one answer does not count as the end.
const QUIET_HOLD: std::time::Duration = std::time::Duration::from_millis(600);

/// Blocks until `busy` has been false for `hold` without a break, or `max`
/// passes. Returns whether it ended quiet.
fn wait_until_quiet(
    mut busy: impl FnMut() -> bool,
    hold: std::time::Duration,
    max: std::time::Duration,
) -> bool {
    let started = std::time::Instant::now();
    let step = (hold / 6).max(std::time::Duration::from_millis(5));
    let mut quiet_since: Option<std::time::Instant> = None;
    while started.elapsed() < max {
        if busy() {
            quiet_since = None;
        } else {
            let since = *quiet_since.get_or_insert_with(std::time::Instant::now);
            if since.elapsed() >= hold {
                return true;
            }
        }
        std::thread::sleep(step);
    }
    false
}
/// How long a spoken suggestion waits for an answer.
const CHOICE_WAIT: std::time::Duration = std::time::Duration::from_secs(6);
/// Suggestions below this priority are not read aloud.
const SPEAK_FROM_PRIORITY: i32 = 50;

fn suggestion_speech_blocked(app: &AppHandle) -> bool {
    let v = voice(app);
    mascot::current(app) == duskie_core::MascotState::Listening
        || lock(&v.speaking).is_some()
        || lock(&v.runtime)
            .as_ref()
            .and_then(|r| r.speaker.as_ref())
            .is_some_and(Speaker::busy)
        || !lock(&app.state::<AppState>().chats).is_empty()
        || media_playback_likely()
}

/// Foreground looks like video/music the user is watching - don't talk over it.
/// Card can still show; only the spoken prompt is skipped. True peak-meter
/// detection (WASAPI sessions) can replace this title/exe heuristic later.
fn media_playback_likely() -> bool {
    let Ok(win) = active_win_pos_rs::get_active_window() else {
        return false;
    };
    if win.process_id == u64::from(std::process::id()) {
        return false;
    }
    let title = win.title.to_lowercase();
    let exe = win
        .process_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    const TITLE_HINTS: &[&str] = &[
        "youtube",
        "netflix",
        "prime video",
        "disney+",
        "disney plus",
        "hulu",
        "twitch",
        "vimeo",
        "spotify",
        " - vlc",
        "media player",
        "plex",
        "crunchyroll",
        "hbo ",
        "max -",
    ];
    const EXE_HINTS: &[&str] = &[
        "vlc.exe",
        "spotify.exe",
        "wmplayer.exe",
        "microsoft.media.player.exe",
        "moviesandtv.exe",
        "plex.exe",
        "potplayer",
        "mpv.exe",
    ];
    TITLE_HINTS.iter().any(|h| title.contains(h)) || EXE_HINTS.iter().any(|h| exe.contains(h))
}

/// The card went: stop waiting for a spoken choice. A card dismissed or
/// acted on also stops the voice; one that timed out lets the headline
/// finish (`stop_voice` false).
pub fn silence_suggestion(app: &AppHandle, stop_voice: bool) {
    let v = voice(app);
    if lock(&v.choosing).take().is_none() {
        return;
    }
    restore_interrupt(app);
    *lock(&v.detailed) = None;
    if stop_voice {
        stop_speaking(app);
    }
    if let Some(l) = lock(&v.runtime).as_ref().and_then(|r| r.listener.as_ref()) {
        l.send(Control::Cancel);
    }
}

/// Hover used to read details aloud after the headline. That TTS runs the
/// echo guard mute while the mic is open for "not now", so details stay on
/// the card only - never spoken during a choice wait.
pub fn read_details(app: &AppHandle, hovered: bool) {
    let _ = (app, hovered);
}

/// Reads a suggestion aloud ("Report.pdf downloaded. Say open, show in
/// folder, or not now.") and takes a spoken choice.
pub fn offer_spoken(app: &AppHandle, ui: &crate::state::Suggestion, priority: i32) {
    let settings = lock(&app.state::<AppState>().settings).voice.clone();
    if !settings.speak_suggestions
        || priority < SPEAK_FROM_PRIORITY
        || ui.options.is_empty()
        || ask::is_open(app)
        || *lock(&app.state::<AppState>().island_hidden)
        || suggestion_speech_blocked(app)
    {
        return;
    }
    let v = voice(app);
    {
        let runtime = lock(&v.runtime);
        let Some(speaker) = runtime.as_ref().and_then(|r| r.speaker.as_ref()) else {
            return;
        };
        let Some(listener) = runtime.as_ref().and_then(|r| r.listener.as_ref()) else {
            // No microphone: never ask for an answer that cannot be heard.
            speaker.say(ui.title.trim());
            return;
        };
        // You can answer while it is still talking.
        listener.send(Control::Interrupt(true));
        speaker.say(&spoken_prompt(&ui.title, &ui.options));
    }
    *lock(&v.speaking) = None;
    *lock(&v.detailed) = None;
    let (id, labels) = (ui.id.clone(), ui.options.clone());
    *lock(&v.choosing) = Some((id.clone(), labels));
    let wanted_id = id.clone();
    listen_after_speaking(
        app,
        move |app| {
            crate::suggestions::current(app).is_some_and(|s| s.id == wanted_id)
                && lock(&voice(app).choosing).is_some()
        },
        None,
    );
    // Nobody answered: stop listening and leave the suggestion on screen.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(MAX_SPEECH.min(std::time::Duration::from_secs(30)) + CHOICE_WAIT);
        let v = voice(&app);
        let stale = lock(&v.choosing)
            .as_ref()
            .is_some_and(|(cid, _)| *cid == id);
        if stale {
            lock(&v.choosing).take();
            restore_interrupt(&app);
            if let Some(l) = lock(&v.runtime).as_ref().and_then(|r| r.listener.as_ref()) {
                l.send(Control::Cancel);
            }
        }
    });
}

/// Talking over Duskie goes back to what Settings say once a spoken
/// suggestion is over.
fn restore_interrupt(app: &AppHandle) {
    if let Some(r) = lock(&voice(app).runtime).as_ref()
        && let Some(l) = r.listener.as_ref()
    {
        l.send(Control::Interrupt(r.key.interrupt));
    }
}

/// Something was heard that is not a choice: keep waiting for one while
/// the card is up. The mic reopens without counting as a question.
fn keep_waiting(app: &AppHandle, id: String, labels: Vec<String>) {
    if crate::suggestions::current(app).is_none_or(|s| s.id != id) {
        restore_interrupt(app);
        return;
    }
    let v = voice(app);
    *lock(&v.choosing) = Some((id, labels));
    let runtime = lock(&v.runtime);
    let speaking = runtime
        .as_ref()
        .and_then(|r| r.speaker.as_ref())
        .is_some_and(Speaker::busy);
    // While it talks, talking over it is heard again on its own.
    if !speaking && let Some(l) = runtime.as_ref().and_then(|r| r.listener.as_ref()) {
        l.send(Control::ListenNow);
    }
}

/// True while any speaker still has audio queued or playing.
pub fn speaker_busy(app: &AppHandle) -> bool {
    let v = voice(app);
    lock(&v.greeter).as_ref().is_some_and(Speaker::busy)
        || lock(&v.runtime)
            .as_ref()
            .and_then(|r| r.speaker.as_ref())
            .is_some_and(Speaker::busy)
}

/// Pause the suggestion dismiss clock only while the prompt (or details)
/// are still playing. Once quiet, the fill drains so the card can time out
/// even if the mic is open for "not now".
pub fn suggestion_dismiss_held(app: &AppHandle) -> bool {
    speaker_busy(app)
}

/// A reply that is basically just a choice ("open", "open it", "not now"),
/// not a sentence that happens to hold one ("can you open the door").
pub fn is_short_reply(text: &str, labels: &[String]) -> bool {
    let words = |s: &str| s.split_whitespace().count();
    let longest = labels.iter().map(|l| words(l)).max().unwrap_or(1).max(2);
    let n = words(text);
    n > 0 && n <= longest + 1
}

/// Short replies match as-is. Longer ones often start with the end of the
/// spoken prompt ("…or not now?") before the real answer - try the tail.
/// Only a trailing dismiss, or a reply that ends with an option name, counts
/// so "open the door please" stays unclear.
pub fn pick_spoken_choice(text: &str, labels: &[String]) -> Choice {
    if is_short_reply(text, labels) {
        return match_choice(text, labels);
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let longest = labels
        .iter()
        .map(|l| l.split_whitespace().count())
        .max()
        .unwrap_or(1)
        .max(2);
    let take = (longest + 1).min(words.len());
    if take == 0 {
        return Choice::Unclear;
    }
    let tail = words[words.len() - take..].join(" ");
    if !is_short_reply(&tail, labels) {
        return Choice::Unclear;
    }
    match match_choice(&tail, labels) {
        Choice::Dismiss => Choice::Dismiss,
        Choice::Option(i) => {
            let norm = |s: &str| -> String {
                s.to_lowercase()
                    .chars()
                    .map(|c| if c.is_alphanumeric() { c } else { ' ' })
                    .collect::<String>()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let label = labels.get(i).map(|l| norm(l)).unwrap_or_default();
            let said = norm(&tail);
            if !label.is_empty() && (said == label || said.ends_with(&format!(" {label}"))) {
                Choice::Option(i)
            } else {
                Choice::Unclear
            }
        }
        Choice::Unclear => Choice::Unclear,
    }
}

/// Only the headline is read, so it ends about when the card would go:
/// "Report.pdf downloaded. Say open, show in folder, or not now."
pub fn spoken_prompt(title: &str, options: &[String]) -> String {
    let mut out = title.trim().trim_end_matches('.').to_owned();
    let names: Vec<String> = options.iter().take(3).map(|o| o.to_lowercase()).collect();
    out.push_str(". Say ");
    out.push_str(&names.join(", "));
    out.push_str(", or not now.");
    out
}

#[derive(Debug, PartialEq)]
pub enum Choice {
    Option(usize),
    Dismiss,
    Unclear,
}

/// What a spoken answer picks: an option by name or position, "yes" for
/// the first, or "not now".
pub fn match_choice(text: &str, labels: &[String]) -> Choice {
    let norm = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let said = norm(text);
    if said.is_empty() {
        return Choice::Unclear;
    }
    let padded = format!(" {said} ");
    // An option named in full wins, longest name first ("open in chrome"
    // before "open").
    let mut by_len: Vec<(usize, String)> = labels.iter().map(|l| norm(l)).enumerate().collect();
    by_len.sort_by_key(|(_, l)| std::cmp::Reverse(l.len()));
    for (i, label) in &by_len {
        if !label.is_empty() && padded.contains(&format!(" {label} ")) {
            return Choice::Option(*i);
        }
    }
    let has = |words: &[&str]| words.iter().any(|w| padded.contains(&format!(" {w} ")));
    if has(&[
        "not now",
        "no",
        "nope",
        "later",
        "dismiss",
        "cancel",
        "skip",
        "never mind",
        "ignore",
    ]) {
        return Choice::Dismiss;
    }
    for (i, words) in [
        &["first", "first one", "number one"][..],
        &["second", "second one", "two", "number two"][..],
        &["third", "third one", "three", "number three"][..],
    ]
    .iter()
    .enumerate()
    {
        if i < labels.len() && has(words) {
            return Choice::Option(i);
        }
    }
    // One word of an option ("chrome" for "Open in Chrome"), if only one
    // option has it.
    let hits: Vec<usize> = labels
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            norm(l)
                .split(' ')
                .filter(|w| w.len() > 3)
                .any(|w| padded.contains(&format!(" {w} ")))
        })
        .map(|(i, _)| i)
        .collect();
    if hits.len() == 1 {
        return Choice::Option(hits[0]);
    }
    if has(&[
        "yes", "yeah", "yep", "sure", "ok", "okay", "do it", "go ahead", "please",
    ]) {
        return Choice::Option(0);
    }
    Choice::Unclear
}

/// Says a sample with the chosen voice.
/// Says a sample line with the chosen voice and speed. Waits (up to 20 s)
/// while a new voice loads, so the button can show it is loading.
pub fn test(app: &AppHandle) -> Result<(), String> {
    let v = voice(app);
    if !models::VOICE.installed(&v.models) {
        return Err("The voice is still downloading.".into());
    }
    let started = std::time::Instant::now();
    while v.starting.load(Ordering::SeqCst)
        && started.elapsed() < std::time::Duration::from_secs(20)
    {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let wanted = lock(&app.state::<AppState>().settings).voice.clone();
    let line = duskie_voice::test_line(&wanted.voice);
    {
        let runtime = lock(&v.runtime);
        if let Some(s) = runtime
            .as_ref()
            .filter(|r| r.key.voice == wanted.voice && r.key.speed == wanted.speed)
            .and_then(|r| r.speaker.as_ref())
        {
            s.say(line);
            return Ok(());
        }
    }
    // Voice off and speaking off: a one-off speaker with the chosen voice.
    start_echo_guard(app);
    let s = Speaker::start_with_events(
        &v.models,
        &wanted.voice,
        wanted.speed,
        Some(speech_events(app)),
    )
    .map_err(|e| e.to_string())?;
    s.say(line);
    let mut greeter = lock(&v.greeter);
    *greeter = Some(s);
    Ok(())
}

/// Downloads the missing models in the background, reporting progress.
/// The voice is installed first so the welcome line can speak before wake/ASR.
pub fn download(app: &AppHandle) -> Result<(), String> {
    let v = voice(app);
    if v.downloading.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let activity_id = format!("voice:{}", ulid::Ulid::new());
    crate::activity::report(
        app,
        &activity_id,
        "voice",
        "Downloading voice models",
        crate::activity::Phase::Downloading,
        None,
        None,
        None,
    );
    v.cancel_download.store(false, Ordering::SeqCst);
    emit_state(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let v = voice(&app);
        let mut failure = None;
        // Greeting needs the voice; wake/ASR can follow.
        let order = [
            &models::VOICE,
            &models::WAKE,
            &models::SPEECH,
            &models::FINAL,
        ];
        for model in order {
            if model.installed(&v.models) {
                continue;
            }
            let result = models::install(model, &v.models, &v.cancel_download, |done, total| {
                crate::activity::report(
                    &app,
                    &activity_id,
                    "voice",
                    &format!("Downloading {}", model.label),
                    crate::activity::Phase::Downloading,
                    Some(done),
                    Some(total).filter(|n| *n > 0),
                    None,
                );
                let _ = app.emit(
                    DOWNLOAD_EVENT,
                    DownloadPayload {
                        label: model.label,
                        done,
                        total,
                        finished: false,
                        error: None,
                    },
                );
            });
            if let Err(e) = result {
                failure = Some(e.to_string());
                break;
            }
            // Open welcome as soon as speech is usable; keep downloading the rest.
            if model.id == models::VOICE.id && failure.is_none() {
                emit_state(&app);
                let pending = voice(&app).pending_welcome_greet.load(Ordering::SeqCst);
                let onboarded = lock(&app.state::<AppState>().settings).onboarded;
                if pending || !onboarded {
                    ask::ensure_welcome(&app);
                }
            }
        }
        v.downloading.store(false, Ordering::SeqCst);
        crate::activity::report(
            &app,
            &activity_id,
            "voice",
            "Voice models",
            if failure.is_some() {
                crate::activity::Phase::Failed
            } else {
                crate::activity::Phase::Completed
            },
            None,
            None,
            failure.clone(),
        );
        let _ = app.emit(
            DOWNLOAD_EVENT,
            DownloadPayload {
                label: "",
                done: 0,
                total: 0,
                finished: true,
                error: failure.clone(),
            },
        );
        if let Some(ref err) = failure {
            log::warn!("voice models: {err}");
        } else {
        }
        refresh(&app);
        emit_state(&app);
        let pending = voice(&app).pending_welcome_greet.load(Ordering::SeqCst);
        let onboarded = lock(&app.state::<AppState>().settings).onboarded;
        if failure.is_none() && (pending || !onboarded) {
            ask::ensure_welcome(&app);
        }
    });
    Ok(())
}

pub fn cancel_download(app: &AppHandle) {
    voice(app).cancel_download.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {

    #[test]
    fn short_closings_end_a_conversation() {
        for t in ["That's all.", "Thanks, Duskie!", "never mind", "Stop"] {
            assert!(ends_conversation(t), "{t}");
        }
        for t in [
            "thanks, now open Spotify",
            "stop the server on port 3000",
            "what's next",
        ] {
            assert!(!ends_conversation(t), "{t}");
        }
    }

    #[test]
    fn a_pause_between_sentences_is_not_the_end() {
        use std::time::Duration;
        let start = std::time::Instant::now();
        let busy = || {
            let t = start.elapsed();
            t < Duration::from_millis(100)
                || (t >= Duration::from_millis(160) && t < Duration::from_millis(260))
        };
        assert!(super::wait_until_quiet(
            busy,
            Duration::from_millis(120),
            Duration::from_secs(2)
        ));
        assert!(start.elapsed() >= Duration::from_millis(380));
    }

    #[test]
    fn typing_keeps_the_mic_closed() {
        assert!(super::is_typing(true, 0, 10_000));
        assert!(super::is_typing(false, 9_000, 10_000));
        assert!(!super::is_typing(false, 5_000, 10_000));
        assert!(!super::is_typing(false, 0, 10_000));
    }

    #[test]
    fn waiting_gives_up_after_the_limit() {
        use std::time::Duration;
        assert!(!super::wait_until_quiet(
            || true,
            Duration::from_millis(30),
            Duration::from_millis(100)
        ));
    }

    #[test]
    fn extra_names_rewrite_to_the_assistant() {
        let fixes = "desky, desuki";
        assert_eq!(apply_fixes("hey desky", fixes, "Duskie"), "hey Duskie");
        assert_eq!(
            apply_fixes("Desuki open mail", fixes, "Duskie"),
            "Duskie open mail"
        );
        assert_eq!(
            apply_fixes("deskys", fixes, "Duskie"),
            "deskys",
            "whole words only"
        );
        assert_eq!(apply_fixes("no change", "", "Duskie"), "no change");
        assert_eq!(apply_fixes("hey desky", "desky", "Orbi"), "hey Orbi");
    }

    #[test]
    fn name_aliases_are_a_comma_list() {
        assert_eq!(
            name_aliases_from_fixes("desky, desuki\ndeskie"),
            vec!["desky".to_owned(), "desuki".to_owned(), "deskie".to_owned()]
        );
    }

    use super::*;

    fn labels(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn matches_spoken_choices() {
        let opts = labels(&["Open", "Show in folder", "Convert to PNG"]);
        assert_eq!(match_choice("Open it", &opts), Choice::Option(0));
        assert_eq!(
            match_choice("show in folder please", &opts),
            Choice::Option(1)
        );
        assert_eq!(match_choice("the third one", &opts), Choice::Option(2));
        assert_eq!(
            match_choice("png", &opts),
            Choice::Unclear,
            "too short to guess"
        );
        assert_eq!(match_choice("convert it", &opts), Choice::Option(2));
        assert_eq!(match_choice("Not now.", &opts), Choice::Dismiss);
        assert_eq!(match_choice("nope", &opts), Choice::Dismiss);
        assert_eq!(match_choice("yes", &opts), Choice::Option(0));
        assert_eq!(match_choice("", &opts), Choice::Unclear);
        assert_eq!(match_choice("what is the weather", &opts), Choice::Unclear);
        let browsers = labels(&["Open", "Open in Chrome"]);
        assert_eq!(match_choice("open in chrome", &browsers), Choice::Option(1));
    }

    #[test]
    fn takes_only_short_replies() {
        let l = labels(&["Open", "Show in folder"]);
        assert!(is_short_reply("open", &l));
        assert!(is_short_reply("open it", &l));
        assert!(is_short_reply("show in folder", &l));
        assert!(is_short_reply("not now", &l));
        assert!(!is_short_reply("can you open the door please", &l));
        assert!(!is_short_reply("", &l));
    }

    #[test]
    fn picks_choice_after_prompt_echo() {
        let l = labels(&["Pull"]);
        // ASR often glues the spoken prompt onto the answer.
        assert_eq!(
            pick_spoken_choice("or not now? Not now.", &l),
            Choice::Dismiss
        );
        assert_eq!(
            pick_spoken_choice("Say pull, or not now. Pull.", &l),
            Choice::Option(0)
        );
        let open = labels(&["Open", "Show in folder"]);
        assert_eq!(
            pick_spoken_choice("can you open the door please", &open),
            Choice::Unclear
        );
    }

    #[test]
    fn reads_a_suggestion_aloud() {
        assert_eq!(
            spoken_prompt(
                "report.pdf downloaded",
                &labels(&["Open", "Show in folder"])
            ),
            "report.pdf downloaded. Say open, show in folder, or not now."
        );
    }
}
