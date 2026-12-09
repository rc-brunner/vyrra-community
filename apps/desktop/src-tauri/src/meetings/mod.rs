pub mod calendar;
mod local;
mod participant;
mod store;
mod transcript;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager, State};
use url::Url;
type Result<T> = std::result::Result<T, &'static str>;
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub uid: String,
    pub title: String,
    pub url: String,
    pub start_ms: i64,
    pub end_ms: i64,
}
#[derive(Clone, Deserialize, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Local,
    Participant,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    name: String,
    image: Option<String>,
    server: String,
    source: String,
    /// Write AI notes when a meeting ends, without being asked for them.
    auto_notes: bool,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Vyrra Notes".into(),
            image: None,
            server: String::new(),
            source: local::sources().first().map(|s| s.0).unwrap_or("").into(),
            auto_notes: false,
        }
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    key: String,
    event: Event,
    mode: Mode,
    phase: String,
    source: String,
    server: String,
    remote: Option<String>,
    transcript: String,
    notes: String,
    error: Option<String>,
    #[serde(default)]
    generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    identity: Option<Profile>,
    /// Started with one click rather than from a scheduled calendar occurrence.
    #[serde(default)]
    adhoc: bool,
    /// A title the user typed or the writing model suggested. Empty uses the event title.
    #[serde(default)]
    title: String,
    /// What the user typed during or after the meeting.
    #[serde(default)]
    mine: String,
    #[serde(default)]
    started_ms: i64,
    /// Recorded time, excluding pauses.
    #[serde(default)]
    duration_ms: u64,
    #[serde(default)]
    notes_error: Option<String>,
}
/// State of the capture in progress, read by the main window and the floating pill.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    key: String,
    title: String,
    phase: String,
    elapsed_ms: u64,
    paused: bool,
    me: f32,
    them: f32,
    backlog: usize,
    warning: Option<String>,
    /// Only the microphone is being recorded: the call's audio could not be captured.
    mic_only: bool,
    /// The newest transcript lines, ahead of the saved transcript the view reloads on its own
    /// clock: the last few saved lines, then what each speaker is saying now.
    lines: Vec<LiveLine>,
}
/// A transcript line as the live view shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LiveLine {
    who: &'static str,
    /// Time into the recording, written as in the saved transcript.
    time: String,
    text: String,
    /// Still being said. The chunk that covers this audio replaces it with the saved line.
    soft: bool,
    /// How many saved lines of this speaker and time come before this one. The view counts the
    /// same lines in its copy of the transcript to tell whether it already holds this one.
    nth: usize,
}
/// Transcript lines without timestamps or invented filler, for the writing model.
pub(crate) fn plain_transcript(text: &str) -> String {
    transcript::plain(&transcript::tidy(text)).join("\n")
}
pub(crate) fn split_record(lines: &[&str], limit: usize) -> Vec<String> {
    transcript::pieces(lines, limit)
}
fn terminal(p: &str) -> bool {
    matches!(
        p,
        "ended" | "missed" | "canceled" | "interrupted" | "failed" | "fatal_error" | "data_deleted"
    )
}
fn valid_link(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || value.len() > 4096
    {
        return false;
    }
    let host = url.host_str().unwrap_or("");
    let path = url.path();
    if host == "meet.google.com" {
        let code = path.trim_matches('/').split('-').collect::<Vec<_>>();
        return code.len() == 3
            && code.iter().map(|s| s.len()).eq([3, 4, 3])
            && code
                .iter()
                .all(|s| s.bytes().all(|c| c.is_ascii_lowercase()));
    }
    if host == "zoom.us"
        || host.ends_with(".zoom.us")
        || host == "zoomgov.com"
        || host.ends_with(".zoomgov.com")
    {
        return ["/j/", "/my/", "/w/"].iter().any(|p| {
            path.strip_prefix(p)
                .is_some_and(|x| !x.is_empty() && !x.contains('/'))
        });
    }
    matches!(
        host,
        "teams.microsoft.com" | "teams.live.com" | "teams.cloud.microsoft"
    ) && ["/l/meetup-join/", "/meet/"]
        .iter()
        .any(|p| path.starts_with(p) && path.len() > p.len())
}
impl Event {
    fn validate(&self) -> Result<()> {
        if self.uid.is_empty()
            || self.uid.len() > 1024
            || self.title.trim().is_empty()
            || self.title.len() > 512
            || !valid_link(&self.url)
        {
            return Err("Choose a Google Meet, Zoom, or Teams calendar call.");
        }
        if self.end_ms <= self.start_ms
            || self.start_ms < now()
            || self.end_ms - self.start_ms > 7 * 86400000
        {
            return Err("Choose an upcoming call with a valid end time.");
        }
        Ok(())
    }
}
#[derive(Clone)]
pub struct Meetings {
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    quit: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    active: Arc<Mutex<Option<String>>>,
    live: Arc<Mutex<Option<Live>>>,
    writing: Arc<Mutex<HashSet<String>>>,
    network: Arc<Mutex<()>>,
}
/// Marks a meeting as having notes written until dropped.
struct Writing(Arc<Mutex<HashSet<String>>>, String);
impl Drop for Writing {
    fn drop(&mut self) {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.1);
    }
}
impl Meetings {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            stop: Default::default(),
            quit: Default::default(),
            paused: Default::default(),
            active: Default::default(),
            live: Default::default(),
            writing: Default::default(),
            network: Default::default(),
        }
    }
    fn change<T>(&self, key: &str, mutate: impl FnOnce(&mut Plan) -> Result<T>) -> Result<T> {
        store::update(&self.dir, |db| {
            mutate(
                db.plans
                    .iter_mut()
                    .find(|p| p.key == key)
                    .ok_or("This meeting is no longer scheduled.")?,
            )
        })
    }
    pub fn is_recording(&self) -> bool {
        self.active
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some()
    }
    pub fn shutdown(&self) {
        self.quit.store(true, Ordering::Release);
        self.stop.store(true, Ordering::Release);
    }
    fn sync(&self, key: &str, allow_create: bool) -> Result<()> {
        let _lock = self.network.lock().unwrap_or_else(|p| p.into_inner());
        let db = store::read(&self.dir)?;
        let plan = db
            .plans
            .iter()
            .find(|p| p.key == key)
            .ok_or("This meeting is unavailable.")?;
        if plan.mode != Mode::Participant || terminal(&plan.phase) {
            return Ok(());
        }
        let client = participant::Client::new(&plan.server)?;
        let bot = if let Some(id) = &plan.remote {
            client.status(id)?
        } else if allow_create {
            client.schedule(
                &plan.event,
                plan.identity.as_ref().unwrap_or(&db.profile),
                &format!("vyrra-{key}-{}", plan.generation),
            )?
        } else {
            return Ok(());
        };
        let transcript = if matches!(
            bot.state.as_str(),
            "ended"
                | "post_processing"
                | "joined_recording"
                | "joined_recording_paused"
                | "leaving"
        ) {
            Some(client.transcript(&bot.id)?)
        } else {
            None
        };
        self.change(key, |p| {
            p.remote = Some(bot.id);
            p.phase = bot.state;
            if let Some(text) = transcript
                && !text.is_empty()
            {
                p.transcript = text;
            }
            p.error = None;
            Ok(())
        })
    }
    /// Writes notes from the transcript and the user's own notes. Automatic runs (`force` false)
    /// are for users who turned them on, and happen once after a meeting ends; a failure is
    /// recorded instead of retried.
    fn notes(&self, app: &AppHandle, key: &str, force: bool) -> Result<()> {
        let db = store::read(&self.dir)?;
        let p = db
            .plans
            .iter()
            .find(|p| p.key == key)
            .ok_or("This meeting is unavailable.")?;
        if !terminal(&p.phase) {
            return if force {
                Err("Finish the meeting before writing notes.")
            } else {
                Ok(())
            };
        }
        if !force && !automatic(&db.profile, p) {
            return Ok(());
        }
        if p.transcript.trim().is_empty() && p.mine.trim().is_empty() {
            return Err("There is no transcript or note to work from yet.");
        }
        if substance(p) < NOTES_NEED {
            // Nothing is recorded on the note, so it can be asked again once it holds more.
            return if force {
                Err("There is too little here to write notes from.")
            } else {
                Ok(())
            };
        }
        let _writing = {
            let mut busy = self.writing.lock().unwrap_or_else(|p| p.into_inner());
            if !busy.insert(key.to_owned()) {
                return Ok(());
            }
            Writing(self.writing.clone(), key.to_owned())
        };
        let title = if p.title.is_empty() {
            p.event.title.clone()
        } else {
            p.title.clone()
        };
        let suggest = p.adhoc && p.title.is_empty() && p.event.uid.starts_with("note:");
        let writer = app.state::<crate::dictation::writing::Writing>();
        match writer.meeting_summary(&title, &p.transcript, &p.mine, suggest) {
            Ok((notes, suggested)) => self.change(key, |p| {
                p.notes = notes;
                p.notes_error = None;
                if let Some(t) = suggested
                    && p.title.is_empty()
                {
                    p.title = t;
                }
                Ok(())
            }),
            Err(error) => {
                self.change(key, |p| {
                    p.notes_error = Some(error.into());
                    Ok(())
                })?;
                Err(error)
            }
        }
    }
    fn reconcile(&self, plan: &Plan, current: Option<&Event>) -> Result<()> {
        if current == Some(&plan.event) {
            return Ok(());
        }
        let _network = self.network.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = store::read(&self.dir)?;
        let Some(saved) = snapshot
            .plans
            .iter()
            .find(|p| p.key == plan.key && p.phase == "scheduled")
        else {
            return Ok(());
        };
        if saved.mode == Mode::Participant
            && let Some(id) = &saved.remote
        {
            let client = participant::Client::new(&saved.server)?;
            match current {
                Some(event) => {
                    client.reschedule(id, event)?;
                }
                None => client.stop(id, true)?,
            }
        }
        self.change(&plan.key, |p| {
            if p.phase == "scheduled" {
                match current {
                    Some(e) => p.event = e.clone(),
                    None => p.phase = "canceled".into(),
                };
                p.error = None;
            }
            Ok(())
        })
    }
    fn due(&self, app: &AppHandle, p: &Plan) {
        let (key, t) = (&p.key, now());
        if p.phase != "scheduled" || p.mode != Mode::Local || p.event.start_ms > t {
            return;
        }
        if self.quit.load(Ordering::Acquire) {
            return;
        }
        if p.event.end_ms <= t || t - p.event.start_ms > 90_000 {
            let _ = self.change(key, |p| {
                if p.phase == "scheduled" {
                    p.phase = "missed".into();
                }
                Ok(())
            });
            return;
        }
        if p.event.uid.starts_with("apple:") {
            match calendar::calls(false) {
                Ok(items) => {
                    let current = items.iter().find(|e| e.uid == p.event.uid);
                    if current != Some(&p.event) {
                        let _ = self.reconcile(p, current);
                        return;
                    }
                }
                Err(error) => {
                    let _ = self.change(key, |plan| {
                        plan.phase = "failed".into();
                        plan.error = Some(error.into());
                        Ok(())
                    });
                    return;
                }
            }
        }
        let mut active = self.active.lock().unwrap_or_else(|p| p.into_inner());
        if active.is_some() {
            return;
        }
        if self
            .change(key, |p| {
                if p.phase == "scheduled" {
                    p.phase = "opening".into();
                    Ok(())
                } else {
                    Err("Meeting already started.")
                }
            })
            .is_err()
        {
            return;
        }
        *active = Some(key.clone());
        drop(active);
        self.capture(app, p.clone());
    }
    /// Runs one capture on its own thread. The caller has already claimed `active`.
    fn capture(&self, app: &AppHandle, plan: Plan) {
        self.stop.store(false, Ordering::Release);
        self.paused.store(false, Ordering::Release);
        *self.live.lock().unwrap_or_else(|p| p.into_inner()) = Some(Live {
            key: plan.key.clone(),
            title: if plan.title.is_empty() {
                plan.event.title.clone()
            } else {
                plan.title.clone()
            },
            phase: "opening".into(),
            ..Default::default()
        });
        let (state, app) = (self.clone(), app.clone());
        std::thread::spawn(move || {
            let result = local::run(&app, &state, &plan);
            let quitting = state.quit.load(Ordering::Acquire);
            let _ = state.change(&plan.key, |p| {
                p.phase = match result {
                    Ok(()) => closing_phase(p, quitting),
                    Err(_) => "failed",
                }
                .into();
                if let Err(error) = result {
                    p.error = Some(error.into());
                }
                Ok(())
            });
            *state.live.lock().unwrap_or_else(|p| p.into_inner()) = None;
            *state.active.lock().unwrap_or_else(|p| p.into_inner()) = None;
            // An app that is quitting has no time to write notes. They can be asked for later.
            if !state.quit.load(Ordering::Acquire) {
                let _ = state.notes(&app, &plan.key, false);
            }
        });
    }
}
/// The least a note must hold before AI notes are written from it, in letters and digits: about
/// two short sentences. Given less, the writing model makes up the rest of a meeting.
const NOTES_NEED: usize = 40;
/// How much a note holds to write AI notes from: the letters and digits of what was said, without
/// timestamps, speaker names and invented filler, and of what the user typed.
fn substance(p: &Plan) -> usize {
    let letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).count();
    plain_transcript(&p.transcript)
        .lines()
        .map(|line| letters(line.split_once(": ").map_or(line, |(_, said)| said)))
        .sum::<usize>()
        + letters(&p.mine)
}
/// Whether a note that ended gets AI notes without being asked: only for a user who wants every
/// note summarized, and once. Not over notes that exist, after a failure or with no transcript.
fn automatic(profile: &Profile, p: &Plan) -> bool {
    profile.auto_notes
        && p.notes.is_empty()
        && p.notes_error.is_none()
        && !p.transcript.trim().is_empty()
}
/// A note of the user's own that holds nothing: no words, none typed, no title.
fn hollow(p: &Plan) -> bool {
    p.adhoc
        && [&p.transcript, &p.mine, &p.notes, &p.title]
            .iter()
            .all(|s| s.trim().is_empty())
}
/// How a capture that ran to its end is filed. One that quitting cut short before it held
/// anything is left for the next launch to clear away, as if the app had been stopped cold.
fn closing_phase(p: &Plan, quitting: bool) -> &'static str {
    if quitting && hollow(p) {
        "interrupted"
    } else {
        "ended"
    }
}
/// Captures that were running when Vyrra stopped are interrupted. macOS relaunches Vyrra when
/// system audio is allowed during a capture, so notes cut off before anything was said, typed
/// or written hold nothing and are dropped rather than listed.
fn recover(db: &mut store::Store) {
    for p in &mut db.plans {
        if p.mode == Mode::Local
            && matches!(
                p.phase.as_str(),
                "opening" | "taking_notes" | "paused" | "processing"
            )
        {
            p.phase = "interrupted".into();
        }
    }
    db.plans
        .retain(|p| !(p.phase == "interrupted" && hollow(p)));
}

pub fn setup(app: &AppHandle) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let state = Meetings::new(app.path().app_local_data_dir()?);
    let handle = app.clone();
    app.manage(state.clone());
    #[cfg(target_os = "macos")]
    {
        let mark = state.dir.join("system-audio-refused");
        ACCESS
            .refused_before
            .store(mark.exists(), Ordering::Relaxed);
        let _ = REFUSED_MARK.set(mark);
    }
    // Note whether this launch begins without system-audio access. Access granted later in the
    // launch then reads as needing Vyrra reopened, even when Meetings hasn't been opened yet.
    let _ = meeting_audio_access();
    std::thread::spawn(move || {
        let Ok(_owner) = store::owner(&state.dir) else {
            return;
        };
        let _ = store::update(&state.dir, |db| {
            recover(db);
            Ok(())
        });
        let network = state.clone();
        let network_app = handle.clone();
        std::thread::spawn(move || {
            while !network.quit.load(Ordering::Acquire) {
                if let Ok(db) = store::read(&network.dir) {
                    let calendar_needed = db.plans.iter().any(|p| {
                        p.event.uid.starts_with("apple:")
                            && matches!(p.phase.as_str(), "scheduled" | "scheduling")
                    });
                    if calendar_needed && let Ok(calls) = calendar::calls(false) {
                        for plan in db
                            .plans
                            .iter()
                            .filter(|p| p.event.uid.starts_with("apple:") && p.phase == "scheduled")
                        {
                            if let Err(error) = network
                                .reconcile(plan, calls.iter().find(|e| e.uid == plan.event.uid))
                            {
                                let _ = network.change(&plan.key, |p| {
                                    p.error = Some(error.into());
                                    Ok(())
                                });
                            }
                        }
                    }
                    for plan in db.plans.iter().filter(|p| {
                        p.mode == Mode::Participant
                            && !terminal(&p.phase)
                            && (p.phase == "scheduling" || p.event.start_ms < now() + 120000)
                    }) {
                        if let Err(e) = network.sync(&plan.key, true) {
                            let _ = network.change(&plan.key, |p| {
                                p.error = Some(e.into());
                                Ok(())
                            });
                        } else {
                            let _ = network.notes(&network_app, &plan.key, false);
                        }
                    }
                }
                for _ in 0..30 {
                    if network.quit.load(Ordering::Acquire) {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        });
        while !state.quit.load(Ordering::Acquire) {
            if let Ok(db) = store::read(&state.dir) {
                for p in &db.plans {
                    state.due(&handle, p);
                }
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    Ok(())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    profile: Profile,
    avatar: String,
    sources: Vec<(&'static str, &'static str)>,
    plans: Vec<Plan>,
    /// The meeting being captured now.
    active: Option<String>,
    /// Meetings whose notes are being written now.
    writing: Vec<String>,
    /// A speech model is loaded, so notes can start.
    ready: bool,
    /// The optional writing model is installed.
    writer: bool,
}
#[tauri::command]
pub fn meeting_list(app: AppHandle, state: State<'_, Meetings>) -> Result<View> {
    view(&app, &state, None)
}
/// One note and what its page needs around it. The floating notes window reads this every second
/// while notes run, so it leaves out the other notes and the participant picture.
#[tauri::command]
pub fn meeting_note(app: AppHandle, state: State<'_, Meetings>, key: String) -> Result<View> {
    view(&app, &state, Some(&key))
}
fn view(app: &AppHandle, state: &Meetings, only: Option<&str>) -> Result<View> {
    let db = store::read(&state.dir)?;
    let avatar = match only {
        Some(_) => String::new(),
        None => participant::avatar(&db.profile),
    };
    let mut profile = db.profile;
    profile.image = profile.image.map(|_| "custom".into());
    Ok(View {
        active: state
            .active
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone(),
        writing: state
            .writing
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .cloned()
            .collect(),
        ready: app.state::<crate::dictation::Dictation>().meeting_ready(),
        writer: app
            .state::<crate::dictation::writing::Writing>()
            .installed(),
        profile,
        avatar,
        sources: local::sources(),
        plans: db
            .plans
            .into_iter()
            .filter(|plan| only.is_none_or(|key| plan.key == key))
            .map(|mut plan| {
                plan.identity = None;
                plan.transcript = transcript::tidy(&plan.transcript);
                plan
            })
            .collect(),
    })
}
#[tauri::command]
pub fn meeting_profile(
    state: State<'_, Meetings>,
    name: String,
    server: String,
    source: String,
) -> Result<()> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err("Use a participant name between 1 and 64 characters.");
    }
    let server = if server.trim().is_empty() {
        String::new()
    } else {
        participant::address(&server)?
    };
    if !source.is_empty() && !local::sources().iter().any(|s| s.0 == source) {
        return Err("Choose a supported audio source.");
    }
    store::update(&state.dir, |d| {
        d.profile.name = name.into();
        d.profile.server = server;
        d.profile.source = source;
        Ok(())
    })
}
/// Chooses whether a note that ends gets AI notes without being asked.
#[tauri::command]
pub fn meeting_auto_notes(state: State<'_, Meetings>, on: bool) -> Result<()> {
    store::update(&state.dir, |d| {
        d.profile.auto_notes = on;
        Ok(())
    })
}
#[tauri::command]
pub async fn meeting_picture(state: State<'_, Meetings>, reset: bool) -> Result<()> {
    let dir = state.dir.clone();
    let image = if reset {
        None
    } else {
        let Some(f) = rfd::AsyncFileDialog::new()
            .set_title("Choose a participant picture")
            .add_filter("Pictures", &["png", "jpg", "jpeg"])
            .pick_file()
            .await
        else {
            return Ok(());
        };
        let path = f.path().to_owned();
        Some(work(move || participant::picture(&path)).await?)
    };
    store::update(&dir, |d| {
        d.profile.image = image;
        Ok(())
    })
}
#[tauri::command]
pub async fn meeting_key(state: State<'_, Meetings>, server: String) -> Result<()> {
    let server = participant::address(&server)?;
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Choose a file containing your Attendee API key")
        .pick_file()
        .await
    else {
        return Ok(());
    };
    let path = file.path().to_owned();
    let _ = state;
    work(move || {
        use std::io::Read;
        let mut text = String::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(2050).read_to_string(&mut text))
            .map_err(|_| "The key file could not be read.")?;
        participant::save_key(&server, text.trim())
    })
    .await
}
async fn work<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "The meeting worker was interrupted.")?
}
#[tauri::command]
pub async fn meeting_schedule(
    state: State<'_, Meetings>,
    app: AppHandle,
    event: Event,
    mode: Mode,
) -> Result<()> {
    event.validate()?;
    let key = format!("{:x}", Sha256::digest(event.uid.as_bytes()));
    let state = state.inner().clone();
    if mode == Mode::Local {
        if local::sources().is_empty() {
            return Err(
                "Local meeting audio is unavailable on this platform. Choose the self-hosted participant.",
            );
        }
        if !app.state::<crate::dictation::Dictation>().meeting_ready() {
            return Err("Install a speech model in Models before scheduling local notes.");
        }
    }
    work(move || {
        let profile = store::read(&state.dir)?.profile;
        if mode == Mode::Participant { participant::Client::new(&profile.server)?; }
        store::update(&state.dir, |db| {
            let old = db.plans.iter().find(|plan| plan.key == key);
            let generation = match old {
                Some(plan) if plan.phase == "canceled" => plan.generation + 1,
                Some(plan) if plan.phase == "scheduling" && mode == Mode::Participant && plan.event == event => return Ok(()),
                Some(_) => return Err("This calendar occurrence already has a plan. Cancel it before scheduling again."),
                None => 0,
            };
            db.plans.retain(|plan| plan.key != key);
            db.plans.insert(0, Plan {
                key:key.clone(), event, mode:mode.clone(), generation,
                phase: if mode == Mode::Local { "scheduled" } else { "scheduling" }.into(),
                source:profile.source.clone(), server:if mode==Mode::Participant {profile.server.clone()} else {String::new()},
                identity:if mode==Mode::Participant {Some(profile.clone())} else {None},
                remote:None, transcript:String::new(), notes:String::new(), error:None,
                adhoc:false, title:String::new(), mine:String::new(), started_ms:0, duration_ms:0, notes_error:None,
            });
            Ok(())
        })?;
        if mode == Mode::Participant && let Err(error)=state.sync(&key,true) {
            state.change(&key,|plan| {plan.error=Some(error.into());Ok(())})?;
            return Err(error);
        }
        Ok(())
    }).await
}
#[tauri::command]
pub async fn meeting_action(
    state: State<'_, Meetings>,
    app: AppHandle,
    key: String,
    action: String,
) -> Result<()> {
    let state = state.inner().clone();
    work(move || {
        if action == "refresh" {
            state.sync(&key, true)?;
            let _ = state.notes(&app, &key, false);
            return Ok(());
        }
        let _serial = state.network.lock().unwrap_or_else(|p| p.into_inner());
        let db = store::read(&state.dir)?;
        let p = db
            .plans
            .iter()
            .find(|p| p.key == key)
            .ok_or("This meeting is unavailable.")?;
        match action.as_str() {
            "delete" if terminal(&p.phase) => store::update(&state.dir, |db| {
                db.plans.retain(|p| p.key != key);
                Ok(())
            }),
            "stop" if !terminal(&p.phase) => {
                if p.mode == Mode::Participant {
                    let client = participant::Client::new(&p.server)?;
                    let id = if let Some(id) = &p.remote {
                        Some(id.clone())
                    } else {
                        client
                            .lookup(&format!("vyrra-{key}-{}", p.generation))?
                            .map(|b| b.id)
                    };
                    if let Some(id) = id {
                        let b = client.status(&id)?;
                        if terminal(&b.state) {
                            let text = if b.state == "ended" {
                                client.transcript(&b.id)?
                            } else {
                                String::new()
                            };
                            return state.change(&key, |p| {
                                p.phase = b.state;
                                p.remote = Some(id);
                                if !text.is_empty() {
                                    p.transcript = text;
                                }
                                Ok(())
                            });
                        } else {
                            client.stop(&b.id, b.state == "scheduled")?;
                            if b.state != "scheduled" {
                                return state.change(&key, |p| {
                                    p.phase = "leaving".into();
                                    p.remote = Some(id);
                                    Ok(())
                                });
                            }
                        }
                    }
                } else if state
                    .active
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .as_deref()
                    == Some(&key)
                {
                    state.stop.store(true, Ordering::Release);
                    return Ok(());
                }
                state.change(&key, |p| {
                    p.phase = "canceled".into();
                    p.error = None;
                    Ok(())
                })
            }
            _ => Err("This action is unavailable in the current meeting state."),
        }
    })
    .await
}
#[tauri::command]
pub fn meeting_stop_active(state: State<'_, Meetings>) {
    state.stop.store(true, Ordering::Release);
}

#[tauri::command]
pub fn meeting_indicator_phase(state: State<'_, Meetings>) -> String {
    let key = state
        .active
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    key.and_then(|k| {
        store::read(&state.dir)
            .ok()?
            .plans
            .into_iter()
            .find(|p| p.key == k)
            .map(|p| p.phase)
    })
    .unwrap_or_default()
}

fn clean_title(title: &str) -> Result<String> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.chars().count() > 200 || title.chars().any(char::is_control) {
        return Err("Use a title under 200 characters.");
    }
    Ok(title)
}
/// Starts notes right away from the microphone and all system audio. When notes are already
/// being taken, returns that meeting instead of starting another.
#[tauri::command]
pub async fn meeting_start(
    state: State<'_, Meetings>,
    app: AppHandle,
    title: Option<String>,
    event: Option<Event>,
) -> Result<String> {
    if local::sources().is_empty() {
        return Err("Meeting notes need macOS or Windows on this computer.");
    }
    if !app.state::<crate::dictation::Dictation>().meeting_ready() {
        return Err("Download a speech model to start notes.");
    }
    let title = clean_title(title.as_deref().unwrap_or(""))?;
    if let Some(e) = &event
        && (e.uid.is_empty()
            || e.uid.len() > 1024
            || e.title.chars().count() > 512
            || !(e.url.is_empty() || valid_link(&e.url)))
    {
        return Err("This calendar event can’t be used for notes.");
    }
    let state = state.inner().clone();
    work(move || {
        let mut active = state.active.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(key) = active.as_ref() {
            return Ok(key.clone());
        }
        let started = now();
        let event = event.unwrap_or_else(|| Event {
            uid: format!("note:{started}"),
            title: String::new(),
            url: String::new(),
            start_ms: started,
            end_ms: 0,
        });
        let key = format!(
            "{:x}",
            Sha256::digest(format!("note:{started}:{}", event.uid))
        );
        let plan = Plan {
            key: key.clone(),
            event,
            mode: Mode::Local,
            phase: "opening".into(),
            source: local::SYSTEM.into(),
            server: String::new(),
            remote: None,
            transcript: String::new(),
            notes: String::new(),
            error: None,
            generation: 0,
            identity: None,
            adhoc: true,
            title,
            mine: String::new(),
            started_ms: started,
            duration_ms: 0,
            notes_error: None,
        };
        store::update(&state.dir, |db| {
            db.plans.insert(0, plan.clone());
            Ok(())
        })?;
        *active = Some(key.clone());
        drop(active);
        state.capture(&app, plan);
        Ok(key)
    })
    .await
}
#[tauri::command]
pub fn meeting_pause(state: State<'_, Meetings>, paused: bool) -> Result<()> {
    if state
        .active
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .is_none()
    {
        return Err("No notes are being taken.");
    }
    state.paused.store(paused, Ordering::Release);
    state.update_live(|l| l.paused = paused);
    Ok(())
}
#[tauri::command]
pub fn meeting_active(state: State<'_, Meetings>) -> Option<Live> {
    state.live.lock().unwrap_or_else(|p| p.into_inner()).clone()
}
#[tauri::command]
pub async fn meeting_update(
    state: State<'_, Meetings>,
    key: String,
    title: Option<String>,
    mine: Option<String>,
) -> Result<()> {
    let title = title.map(|t| clean_title(&t)).transpose()?;
    if mine.as_ref().is_some_and(|m| m.len() > 200_000) {
        return Err("These notes are too long to save.");
    }
    let state = state.inner().clone();
    work(move || {
        let renamed = title.clone();
        state.change(&key, |p| {
            if let Some(t) = title {
                p.title = t;
            }
            if let Some(m) = mine {
                p.mine = m;
            }
            Ok(())
        })?;
        if let Some(t) = renamed {
            state.update_live(|l| {
                if l.key == key {
                    l.title = t;
                }
            });
        }
        Ok(())
    })
    .await
}
#[tauri::command]
pub async fn meeting_summarize(
    state: State<'_, Meetings>,
    app: AppHandle,
    key: String,
) -> Result<()> {
    let state = state.inner().clone();
    work(move || state.notes(&app, &key, true)).await
}
#[tauri::command]
pub async fn meeting_ask(
    state: State<'_, Meetings>,
    app: AppHandle,
    key: String,
    question: String,
) -> Result<String> {
    let question = question.trim().to_owned();
    if question.is_empty() || question.chars().count() > 500 {
        return Err("Ask a question under 500 characters.");
    }
    let state = state.inner().clone();
    work(move || {
        let db = store::read(&state.dir)?;
        let p = db
            .plans
            .iter()
            .find(|p| p.key == key)
            .ok_or("This meeting is unavailable.")?;
        if [&p.transcript, &p.mine, &p.notes]
            .iter()
            .all(|t| t.trim().is_empty())
        {
            return Err("There is nothing to ask about yet.");
        }
        let record = transcript::tidy(&p.transcript);
        let context = transcript::context(&question, &p.mine, &p.notes, &record, 9_000);
        app.state::<crate::dictation::writing::Writing>()
            .meeting_answer(&question, &context)
    })
    .await
}
/// The window that holds one note on its own, floating above the call.
pub const PANEL: &str = "notes";
/// The floating notes window's size in points, and its distance from the screen's edges.
const PANEL_WIDTH: f64 = 420.0;
const PANEL_HEIGHT: f64 = 720.0;
const PANEL_MARGIN: f64 = 14.0;
/// Where the floating notes first open: the top right of the screen the main window is on.
fn panel_frame(app: &AppHandle) -> Option<(f64, f64, f64)> {
    let monitor = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let (left, top) = (
        area.position.x as f64 / scale,
        area.position.y as f64 / scale,
    );
    let (width, height) = (
        area.size.width as f64 / scale,
        area.size.height as f64 / scale,
    );
    Some((
        left + width - PANEL_WIDTH - PANEL_MARGIN,
        top + PANEL_MARGIN,
        (height - 2.0 * PANEL_MARGIN).clamp(420.0, PANEL_HEIGHT),
    ))
}
/// One opening of the floating notes at a time, so notes starting and a click can't both build it.
static PANEL_OPENING: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Shows one note in the floating window, building the window the first time. With `focus` it
/// comes to the front; without, it appears above other windows and leaves the keyboard where it was.
/// Never call it on the main thread: building the window waits for the main thread.
fn open_panel(app: &AppHandle, key: &str, focus: bool) -> Result<()> {
    if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Unknown meeting.");
    }
    let _opening = PANEL_OPENING.lock().unwrap_or_else(|p| p.into_inner());
    let route = format!("#/note-panel/{key}");
    if let Some(window) = app.get_webview_window(PANEL) {
        window
            .eval(format!("window.location.hash = '{route}'"))
            .map_err(|_| "The notes could not be opened.")?;
        let _ = window.unminimize();
        let _ = window.show();
        if focus {
            let _ = window.set_focus();
        }
        return Ok(());
    }
    let mut builder = tauri::WebviewWindowBuilder::new(
        app,
        PANEL,
        tauri::WebviewUrl::App(format!("index.html{route}").into()),
    )
    .title("Vyrra notes")
    .inner_size(PANEL_WIDTH, PANEL_HEIGHT)
    .min_inner_size(340.0, 420.0)
    .always_on_top(true)
    .visible_on_all_workspaces(true)
    .focused(focus);
    if let Some((x, y, height)) = panel_frame(app) {
        builder = builder.position(x, y).inner_size(PANEL_WIDTH, height);
    }
    let window = builder
        .build()
        .map_err(|_| "The notes window could not open.")?;
    if focus {
        let _ = window.set_focus();
    }
    Ok(())
}
/// Opens the floating notes as their capture starts, on the capture's own thread. Notes started in
/// Vyrra come to the front; scheduled notes leave the call in front. If the window can't open,
/// notes started in Vyrra show in the main window instead.
fn show_live_panel(app: &AppHandle, key: &str, focus: bool) {
    if open_panel(app, key, focus).is_err() && focus {
        let _ = meeting_focus(app.clone(), Some(key.to_string()));
    }
}
/// Opens one note in a window of its own: the live transcript, your notes and questions, which
/// stays above other windows and can be moved anywhere on the desktop. Closing it only hides it, so
/// it opens again where it was left. It is async because building a window inside a synchronous
/// command deadlocks on Windows, and on macOS a synchronous command runs on the main thread.
#[tauri::command]
pub async fn meeting_panel(app: AppHandle, key: String) -> Result<()> {
    open_panel(&app, &key, true)
}
/// Keeps the floating notes above other windows and on every desktop, or lets them be an ordinary window.
#[tauri::command]
pub fn meeting_panel_pin(app: AppHandle, on: bool) -> Result<()> {
    let window = app
        .get_webview_window(PANEL)
        .ok_or("The notes window is closed.")?;
    window
        .set_always_on_top(on)
        .map_err(|_| "The notes window could not change.")?;
    let _ = window.set_visible_on_all_workspaces(on);
    Ok(())
}
/// Brings the main window forward, optionally on one meeting. Used by the floating notes.
#[tauri::command]
pub fn meeting_focus(app: AppHandle, key: Option<String>) -> Result<()> {
    let window = app
        .get_webview_window("main")
        .ok_or("The main window is unavailable.")?;
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    if let Some(key) = key {
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Unknown meeting.");
        }
        window
            .eval(format!("window.location.hash = '#/meetings/{key}'"))
            .map_err(|_| "The meeting could not be opened.")?;
    }
    Ok(())
}
#[tauri::command]
pub fn meeting_open_link(url: String) -> Result<()> {
    if !valid_link(&url) {
        return Err("Only Google Meet, Zoom and Teams links can be opened.");
    }
    open::that_detached(&url).map_err(|_| "The meeting link could not be opened.")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrivacyPane {
    Screen,
    Microphone,
    Calendar,
}
/// Opens one fixed privacy pane so the user can allow what notes need.
#[tauri::command]
pub fn meeting_open_settings(pane: PrivacyPane) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let anchor = match pane {
            PrivacyPane::Screen => "Privacy_ScreenCapture",
            PrivacyPane::Microphone => "Privacy_Microphone",
            PrivacyPane::Calendar => "Privacy_Calendars",
        };
        open::that_detached(format!(
            "x-apple.systempreferences:com.apple.preference.security?{anchor}"
        ))
        .map_err(|_| "System Settings could not be opened.")
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pane;
        Err("Open your system privacy settings to allow audio capture.")
    }
}

/// Asks macOS again for the access that system audio needs. macOS keeps this permission against
/// the signature of the copy that first asked for it, so a copy signed differently is refused
/// without a prompt while its switch still shows on, and switching it off and on changes nothing.
/// Clearing Vyrra's own entry lets this copy ask afresh. The user then turns the new switch on.
#[tauri::command]
pub async fn meeting_repair_audio(app: AppHandle) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let id = app.config().identifier.clone();
        work(move || {
            // Access that works, or that only waits for Vyrra to be reopened, is never cleared.
            let cleared =
                meeting_audio_access() != AudioAccess::NotGranted || clear_capture_entry(&id);
            crate::native::request_screen_capture();
            // macOS lists Vyrra a moment after the request. Open the pane once it is there.
            std::thread::sleep(Duration::from_millis(700));
            meeting_open_settings(PrivacyPane::Screen)?;
            if cleared {
                Ok(())
            } else {
                Err(
                    "Vyrra couldn’t clear its old entry. In System Settings, select Vyrra Desktop under Screen & System Audio Recording and remove it with −. Add it again with +, turn it on, then quit and reopen Vyrra.",
                )
            }
        })
        .await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err("Open your system privacy settings to allow audio capture.")
    }
}
/// Whether system audio can be recorded, for the notices shown before and during notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum AudioAccess {
    /// This platform has no such permission.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Unsupported,
    /// macOS reports no access, or went on refusing captures after Vyrra was reopened. The repair
    /// applies.
    NotGranted,
    /// macOS reports access that this copy can't use yet. It was without it earlier in this launch,
    /// or macOS has just refused a capture. A running app gets the access when it is reopened.
    Restart,
    Granted,
}
/// What this launch has learned about system-audio access beyond what macOS reports now.
#[cfg(any(test, target_os = "macos"))]
struct AccessEvidence {
    /// macOS has reported no access since Vyrra opened, or since a capture last started.
    without: AtomicBool,
    /// How the latest system-audio capture went.
    capture: std::sync::atomic::AtomicU8,
    /// An earlier launch already had a capture refused while macOS reported access, and none has
    /// started since. Reopening Vyrra has been tried.
    refused_before: AtomicBool,
}
#[cfg(any(test, target_os = "macos"))]
impl AccessEvidence {
    const STARTED: u8 = 1;
    /// Started although macOS reported no access, so its report can't be trusted in this launch.
    const PROVEN: u8 = 2;
    const REFUSED: u8 = 3;
    const fn new() -> Self {
        Self {
            without: AtomicBool::new(false),
            capture: std::sync::atomic::AtomicU8::new(0),
            refused_before: AtomicBool::new(false),
        }
    }
    /// Records what macOS did with a system-audio capture: let it start, or refused it. `granted`
    /// is what macOS reported at that moment. True when it refused although it has reported access
    /// ever since Vyrra opened, which is worth remembering for the next launch.
    fn answered(&self, started: bool, granted: bool) -> bool {
        let capture = match (started, granted) {
            (true, true) => Self::STARTED,
            (true, false) => Self::PROVEN,
            (false, _) => Self::REFUSED,
        };
        // Stored first, so a reader never pairs the earlier outcome with the flags set below.
        self.capture.store(capture, Ordering::Relaxed);
        if started {
            // The access has reached this copy, so the launch is no longer without it.
            self.without.store(false, Ordering::Relaxed);
            self.refused_before.store(false, Ordering::Relaxed);
            return false;
        }
        if !granted {
            self.without.store(true, Ordering::Relaxed);
        }
        !self.without.load(Ordering::Relaxed)
    }
    /// `granted` is what macOS reports now.
    fn access(&self, granted: bool) -> AudioAccess {
        if !granted {
            self.without.store(true, Ordering::Relaxed);
        }
        let without = self.without.load(Ordering::Relaxed);
        match self.capture.load(Ordering::Relaxed) {
            // A capture started while macOS reported no access, so the capture is the better witness.
            Self::PROVEN => AudioAccess::Granted,
            _ if !granted => AudioAccess::NotGranted,
            // Refused although macOS has reported access ever since Vyrra opened, and reopening
            // Vyrra didn't cure it last time. The repair is offered.
            Self::REFUSED if !without && self.refused_before.load(Ordering::Relaxed) => {
                AudioAccess::NotGranted
            }
            // Access switched on during this launch doesn't reach a running app, and a first
            // refusal while macOS reports access is treated the same way.
            Self::REFUSED => AudioAccess::Restart,
            _ if without => AudioAccess::Restart,
            _ => AudioAccess::Granted,
        }
    }
}
#[cfg(target_os = "macos")]
static ACCESS: AccessEvidence = AccessEvidence::new();
/// Present while the last word on system audio is a refusal that came with macOS reporting access.
#[cfg(target_os = "macos")]
static REFUSED_MARK: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
#[cfg(target_os = "macos")]
fn system_audio_answered(started: bool) {
    let remember = ACCESS.answered(started, crate::native::screen_capture_granted());
    let Some(mark) = REFUSED_MARK.get() else {
        return;
    };
    if started {
        let _ = std::fs::remove_file(mark);
    } else if remember {
        let _ = std::fs::write(mark, []);
    }
}
#[tauri::command]
pub fn meeting_audio_access() -> AudioAccess {
    #[cfg(target_os = "macos")]
    {
        ACCESS.access(crate::native::screen_capture_granted())
    }
    #[cfg(not(target_os = "macos"))]
    {
        AudioAccess::Unsupported
    }
}
/// Removes this app's Screen & System Audio Recording entry so macOS will take a fresh request.
/// False when the entry may still be there. Nothing to remove counts as removed.
#[cfg(target_os = "macos")]
fn clear_capture_entry(id: &str) -> bool {
    use std::{
        process::{Command, Stdio},
        time::Instant,
    };
    // Once per launch. A second press must not remove the entry macOS made after the first.
    static CLEARED: AtomicBool = AtomicBool::new(false);
    // macOS knows an unbundled development run as its terminal, so the entry under Vyrra's name
    // belongs to an installed copy and is not this run's to remove.
    let bundled = std::env::current_exe()
        .is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"));
    if !bundled || CLEARED.load(Ordering::Relaxed) {
        return true;
    }
    let Ok(mut reset) = Command::new("/usr/bin/tccutil")
        .args(["reset", "ScreenCapture", id])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    // It answers within a moment. One that hangs must not hold the button forever.
    let until = Instant::now() + Duration::from_secs(5);
    let cleared = loop {
        match reset.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = reset.kill();
                let _ = reset.wait();
                break false;
            }
        }
    };
    if cleared {
        CLEARED.store(true, Ordering::Relaxed);
    }
    cleared
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn access_granted_after_a_launch_went_without_it_needs_a_restart() {
        let launch = AccessEvidence::new();
        assert_eq!(launch.access(false), AudioAccess::NotGranted);
        // The switch was turned on while Vyrra kept running.
        assert_eq!(launch.access(true), AudioAccess::Restart);
        assert!(!launch.answered(false, true));
        assert_eq!(launch.access(true), AudioAccess::Restart);
        // A capture that starts proves the access works.
        assert!(!launch.answered(true, true));
        assert_eq!(launch.access(true), AudioAccess::Granted);
        assert_eq!(
            serde_json::to_string(&AudioAccess::NotGranted).unwrap(),
            "\"not_granted\""
        );
    }
    #[test]
    fn a_refusal_while_macos_reports_access_gets_the_repair_only_after_a_reopen_fails() {
        // The switch may have been turned off and on in one visit to System Settings, so the
        // first answer is to reopen Vyrra. The refusal is remembered for the next launch.
        let launch = AccessEvidence::new();
        assert_eq!(launch.access(true), AudioAccess::Granted);
        assert!(launch.answered(false, true));
        assert_eq!(launch.access(true), AudioAccess::Restart);

        // Reopened, and refused again: reopening isn't the cure.
        let reopened = AccessEvidence::new();
        reopened.refused_before.store(true, Ordering::Relaxed);
        assert_eq!(reopened.access(true), AudioAccess::Granted);
        assert!(reopened.answered(false, true));
        assert_eq!(reopened.access(true), AudioAccess::NotGranted);
        // The repair cleared the entry and the user turned the new switch on.
        assert_eq!(reopened.access(false), AudioAccess::NotGranted);
        assert_eq!(reopened.access(true), AudioAccess::Restart);

        // Reopened, and the capture starts: the earlier refusal is forgotten.
        let cured = AccessEvidence::new();
        cured.refused_before.store(true, Ordering::Relaxed);
        assert!(!cured.answered(true, true));
        assert_eq!(cured.access(true), AudioAccess::Granted);
        assert!(cured.answered(false, true));
        assert_eq!(cured.access(true), AudioAccess::Restart);
    }
    #[test]
    fn a_capture_that_started_without_reported_access_outranks_the_report() {
        let launch = AccessEvidence::new();
        assert_eq!(launch.access(false), AudioAccess::NotGranted);
        // macOS can go on reporting what it did when Vyrra opened.
        assert!(!launch.answered(true, false));
        assert_eq!(launch.access(false), AudioAccess::Granted);
        assert_eq!(launch.access(true), AudioAccess::Granted);
        assert!(!launch.answered(false, false));
        assert_eq!(launch.access(false), AudioAccess::NotGranted);
    }
    #[test]
    fn access_withdrawn_after_a_capture_started_is_reported() {
        let launch = AccessEvidence::new();
        assert!(!launch.answered(true, true));
        assert_eq!(launch.access(true), AudioAccess::Granted);
        // The switch was turned off while Vyrra kept running.
        assert_eq!(launch.access(false), AudioAccess::NotGranted);
        // And on again, which a running app doesn't pick up.
        assert_eq!(launch.access(true), AudioAccess::Restart);
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn a_development_run_leaves_the_installed_copys_entry_alone() {
        // The test binary is not inside an app bundle, so nothing is run and nothing is cleared.
        assert!(clear_capture_entry("com.example.not-installed"));
    }
    #[test]
    fn only_supported_meeting_urls_can_be_launched_and_stale_calls_are_rejected() {
        for u in [
            "https://meet.google.com/aaa-bbbb-ccc",
            "https://us02web.zoom.us/j/123456?pwd=test",
            "https://teams.microsoft.com/l/meetup-join/19%3ameeting",
        ] {
            assert!(valid_link(u));
        }
        for u in [
            "https://meet.google.com.example.com/aaa-bbbb-ccc",
            "https://zoom.us@notzoom.test/j/3",
            "https://zoom.us/signin",
            "file:///tmp/x",
            "javascript:alert(1)",
            "https://meet.google.com:567/aaa-bbbb-ccc",
        ] {
            assert!(!valid_link(u));
        }
        let mut e = Event {
            uid: "A".into(),
            title: "Session".into(),
            url: "https://meet.google.com/aaa-bbbb-ccc".into(),
            start_ms: now() + 60000,
            end_ms: now() + 120000,
        };
        assert!(e.validate().is_ok());
        e.start_ms = now() - 1000;
        assert!(e.validate().is_err());
    }
    #[test]
    fn older_meeting_files_load_and_titles_are_bounded() {
        let old = r#"{"profile":{"name":"Vyrra Notes","image":null,"server":"","source":"com.apple.Safari"},
            "plans":[{"key":"k","event":{"uid":"a","title":"Standup","url":"https://meet.google.com/aaa-bbbb-ccc","startMs":1,"endMs":2},
            "mode":"local","phase":"ended","source":"com.apple.Safari","server":"","remote":null,"transcript":"Microphone: hi","notes":"","error":null}]}"#;
        let db: store::Store = serde_json::from_str(old).unwrap();
        let p = &db.plans[0];
        assert!(!p.adhoc && p.title.is_empty() && p.mine.is_empty() && p.duration_ms == 0);
        // A profile from before the setting existed leaves AI notes to be asked for.
        assert!(!db.profile.auto_notes);
        assert_eq!(
            clean_title("Weekly\u{7}sync").unwrap_err(),
            "Use a title under 200 characters."
        );
        assert_eq!(clean_title("  Weekly   sync ").unwrap(), "Weekly sync");
        assert!(clean_title(&"x".repeat(201)).is_err());
    }
    #[test]
    fn restart_interrupts_captures_and_drops_empty_notes() {
        let plan = |key: &str, phase: &str, adhoc: bool, transcript: &str| {
            format!(
                r#"{{"key":"{key}","event":{{"uid":"note:1","title":"","url":"","startMs":1,"endMs":0}},"mode":"local","phase":"{phase}","source":"system","server":"","remote":null,"transcript":"{transcript}","notes":"","error":null,"adhoc":{adhoc}}}"#
            )
        };
        let json = format!(
            r#"{{"profile":{{"name":"Vyrra Notes","image":null,"server":"","source":"system"}},"plans":[{},{},{},{},{}]}}"#,
            plan("empty", "taking_notes", true, ""),
            plan("old", "interrupted", true, " "),
            plan("spoken", "paused", true, "[00:01] Me: hi"),
            plan("scheduled", "opening", false, ""),
            plan("done", "ended", true, ""),
        );
        let mut db: store::Store = serde_json::from_str(&json).unwrap();
        recover(&mut db);
        let left: Vec<_> = db
            .plans
            .iter()
            .map(|p| (p.key.as_str(), p.phase.as_str()))
            .collect();
        assert_eq!(
            left,
            [
                ("spoken", "interrupted"),
                ("scheduled", "interrupted"),
                ("done", "ended")
            ]
        );
        // Quitting ends a capture in an orderly way. One that held nothing yet is filed so the
        // next launch clears it away too, while Stop keeps the note it was pressed on.
        let filed = |key: &str, quitting: bool| {
            let plan = db.plans.iter().find(|p| p.key == key).unwrap();
            closing_phase(plan, quitting)
        };
        assert_eq!(filed("done", true), "interrupted");
        assert_eq!(filed("done", false), "ended");
        assert_eq!(filed("spoken", true), "ended");
        assert_eq!(filed("scheduled", true), "ended");
    }
    #[test]
    fn updates_survive_restart_and_an_unreadable_store_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        store::update(path, |db| {
            db.profile.name = "Nova".into();
            Ok(())
        })
        .unwrap();
        assert_eq!(store::read(path).unwrap().profile.name, "Nova");
        assert!(!store::read(path).unwrap().profile.auto_notes);
        store::update(path, |db| {
            db.profile.auto_notes = true;
            Ok(())
        })
        .unwrap();
        let kept = store::read(path).unwrap().profile;
        assert!(kept.auto_notes && kept.name == "Nova");
        assert!(
            std::fs::read_to_string(path.join("meetings-v1.json"))
                .unwrap()
                .contains(r#""autoNotes":true"#)
        );
        let lock = store::owner(path).unwrap();
        assert!(store::owner(path).is_err());
        drop(lock);
        assert!(store::owner(path).is_ok());
        std::fs::write(path.join("meetings-v1.json"), "broken").unwrap();
        assert!(
            store::update(path, |db| {
                db.profile.name = "New".into();
                Ok(())
            })
            .is_err()
        );
        assert_eq!(
            std::fs::read_to_string(path.join("meetings-v1.json")).unwrap(),
            "broken"
        );
    }
    #[test]
    fn ai_notes_wait_to_be_asked_for_and_need_something_to_go_on() {
        let plan = |transcript: &str, mine: &str, notes: &str, failed: bool| -> Plan {
            serde_json::from_value(serde_json::json!({
                "key": "k",
                "event": {"uid": "note:1", "title": "", "url": "", "startMs": 1, "endMs": 0},
                "mode": "local", "phase": "ended", "source": "system", "server": "", "remote": null,
                "transcript": transcript, "notes": notes, "error": null, "adhoc": true, "mine": mine,
                "notesError": failed.then_some("The writing model stopped."),
            }))
            .unwrap()
        };
        let spoken = "[00:01] Me: We agreed to ship the update on Friday.";
        let on = Profile {
            auto_notes: true,
            ..Profile::default()
        };
        // Notes wait to be asked for, unless the user wants every note summarized.
        assert!(!automatic(
            &Profile::default(),
            &plan(spoken, "", "", false)
        ));
        assert!(automatic(&on, &plan(spoken, "", "", false)));
        // Then they are written once: not over notes, after a failure or from no transcript.
        assert!(!automatic(&on, &plan(spoken, "", "## Summary", false)));
        assert!(!automatic(&on, &plan(spoken, "", "", true)));
        assert!(!automatic(&on, &plan(" ", "Typed by hand.", "", false)));

        // What a note holds counts without timestamps and speakers, in any script, and with
        // what the user typed.
        assert_eq!(substance(&plan("[00:00] Me: Hello.", "", "", false)), 5);
        assert_eq!(substance(&plan(spoken, "", "", false)), 31);
        assert_eq!(substance(&plan(spoken, "Ask Ana: 2 quotes", "", false)), 44);
        assert_eq!(
            substance(&plan("[00:03] Them: 我们周五发布更新。", "", "", false)),
            8
        );
        assert_eq!(substance(&plan("", " \n ", "", false)), 0);
        // Filler the speech model invents over silence is not something to go on.
        assert_eq!(substance(&plan("[00:04] Me: Thank you.", "", "", false)), 0);

        // A word or a single short sentence is not a meeting. Two sentences are enough.
        assert!(substance(&plan("[00:00] Me: Hello.", "", "", false)) < NOTES_NEED);
        let asked = "[00:01] Me: Can you send the contract to Dana by Monday?";
        assert!(substance(&plan(asked, "", "", false)) < NOTES_NEED);
        let answered =
            format!("{asked}\n[00:06] Them: Yes, and I will book the venue for the ninth.");
        assert!(substance(&plan(&answered, "", "", false)) >= NOTES_NEED);
    }
}
