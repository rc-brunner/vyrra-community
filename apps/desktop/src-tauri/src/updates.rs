//! One-click updates from the signed release feed on GitHub. macOS only for now; other
//! platforms point people to the Releases page.
//!
//! The webview has no updater permissions. It calls the commands below, which read the feed,
//! download the archive, check its signature against the public key in tauri.conf.json,
//! replace the app bundle and open the new version.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::{
    dictation::{Dictation, writing::Writing},
    meetings::Meetings,
};

const RELEASES: &str = "https://github.com/rc-brunner/vyrra-community/releases";
const SUPPORTED: bool = cfg!(target_os = "macos");
const FILE: &str = "updates-v1.json";
const TIMEOUT: Duration = Duration::from_secs(30);
/// Automatic checks: one shortly after launch, then at most every 12 hours.
const FIRST_CHECK: Duration = Duration::from_secs(20);
const WAKE: Duration = Duration::from_secs(60 * 60);
const CHECK_EVERY_MS: i64 = 12 * 60 * 60 * 1000;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
    /// The new version is on disk; it opens on the next launch or restart.
    Installed,
    Restarting,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    supported: bool,
    current: String,
    phase: Phase,
    version: Option<String>,
    notes: Option<String>,
    /// Release date, Unix milliseconds.
    date: Option<i64>,
    received: u64,
    total: Option<u64>,
    error: Option<String>,
    checked_at: Option<i64>,
    auto: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    auto: bool,
    checked_at: Option<i64>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            auto: true,
            checked_at: None,
        }
    }
}

fn load(file: &Path) -> Saved {
    fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(file: &Path, saved: Saved) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(&saved)?)?;
    fs::rename(tmp, file)
}

/// Clears the busy flag when an update action ends, however it ends.
struct Job(Arc<AtomicBool>);
impl Drop for Job {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Clone)]
pub struct Updates {
    file: PathBuf,
    status: Arc<Mutex<Status>>,
    pending: Arc<Mutex<Option<Update>>>,
    busy: Arc<AtomicBool>,
}

impl Updates {
    fn new(file: PathBuf, current: String) -> Self {
        let saved = load(&file);
        Self {
            file,
            status: Arc::new(Mutex::new(Status {
                supported: SUPPORTED,
                current,
                auto: saved.auto,
                checked_at: saved.checked_at,
                ..Default::default()
            })),
            pending: Default::default(),
            busy: Default::default(),
        }
    }
    fn lock(&self) -> MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn set_pending(&self, update: Option<Update>) {
        *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = update;
    }
    fn pending_update(&self) -> Option<Update> {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn snapshot(&self) -> Status {
        self.lock().clone()
    }
    fn job(&self) -> Option<Job> {
        (!self.busy.swap(true, Ordering::AcqRel)).then(|| Job(self.busy.clone()))
    }
    fn fail(&self, error: &str) {
        self.lock().error = Some(error.into());
    }
    fn persist(&self) {
        let saved = {
            let s = self.lock();
            Saved {
                auto: s.auto,
                checked_at: s.checked_at,
            }
        };
        let _ = save(&self.file, saved);
    }
    fn due(&self, at: i64) -> bool {
        let s = self.lock();
        s.auto
            && matches!(s.phase, Phase::Idle | Phase::UpToDate | Phase::Available)
            && s.checked_at.is_none_or(|last| at - last >= CHECK_EVERY_MS)
    }

    /// Asks the feed for a newer version. Quiet checks (the automatic ones) keep errors to
    /// themselves, so being offline never shows up as a problem.
    async fn check(&self, app: &AppHandle, quiet: bool) {
        if !SUPPORTED {
            return;
        }
        let Some(_job) = self.job() else { return };
        let before = {
            let mut s = self.lock();
            if matches!(s.phase, Phase::Installed | Phase::Restarting) {
                return;
            }
            s.error = None;
            std::mem::replace(&mut s.phase, Phase::Checking)
        };
        let found = match app.updater_builder().timeout(TIMEOUT).build() {
            Ok(updater) => updater.check().await,
            Err(e) => Err(e),
        };
        match found {
            Ok(Some(update)) => {
                let (version, notes, date) = (
                    update.version.clone(),
                    update.body.clone().filter(|n| !n.trim().is_empty()),
                    update
                        .date
                        .map(|d| (d.unix_timestamp_nanos() / 1_000_000) as i64),
                );
                self.set_pending(Some(update));
                let mut s = self.lock();
                s.phase = Phase::Available;
                s.version = Some(version);
                s.notes = notes;
                s.date = date;
                s.checked_at = Some(now());
            }
            Ok(None) => {
                self.set_pending(None);
                let mut s = self.lock();
                s.phase = Phase::UpToDate;
                s.version = None;
                s.notes = None;
                s.date = None;
                s.checked_at = Some(now());
            }
            Err(e) => {
                let mut s = self.lock();
                s.phase = if before == Phase::Checking {
                    Phase::Idle
                } else {
                    before
                };
                if !quiet {
                    s.error = Some(explain(&e).into());
                }
            }
        }
        self.persist();
    }

    /// Downloads, verifies and installs the update found by the last check, then opens the new
    /// version unless something started recording in the meantime.
    async fn install(&self, app: &AppHandle) {
        if !SUPPORTED {
            return;
        }
        let Some(_job) = self.job() else { return };
        if let Some(reason) = busy_reason(app) {
            return self.fail(reason);
        }
        let Some(update) = self.pending_update() else {
            return self.fail("Check for updates first.");
        };
        {
            let mut s = self.lock();
            s.phase = Phase::Downloading;
            s.received = 0;
            s.total = None;
            s.error = None;
        }
        let (progress, finished) = (self.clone(), self.clone());
        let result = update
            .download_and_install(
                move |chunk, total| {
                    let mut s = progress.lock();
                    s.received += chunk as u64;
                    s.total = total;
                },
                move || finished.lock().phase = Phase::Installing,
            )
            .await;
        if let Err(e) = result {
            let mut s = self.lock();
            s.phase = Phase::Available;
            s.error = Some(explain(&e).into());
            return;
        }
        self.set_pending(None);
        self.lock().phase = Phase::Installed;
        if busy_reason(app).is_none() {
            self.relaunch(app);
        }
    }

    fn relaunch(&self, app: &AppHandle) {
        self.lock().phase = Phase::Restarting;
        // Open the app again only after this process has exited, so the new copy can take the
        // meeting scheduler lock and the global shortcuts.
        #[cfg(target_os = "macos")]
        if let Some(bundle) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.ancestors().nth(3).map(Path::to_path_buf))
            .filter(|b| b.extension().is_some_and(|e| e == "app"))
        {
            use std::process::{Command, Stdio};
            const WAIT_THEN_OPEN: &str = r#"i=0; while kill -0 "$1" 2>/dev/null && [ "$i" -lt 300 ]; do sleep 0.1; i=$((i+1)); done; exec /usr/bin/open "$2""#;
            let spawned = Command::new("/bin/sh")
                .args(["-c", WAIT_THEN_OPEN, "vyrra-relaunch"])
                .arg(std::process::id().to_string())
                .arg(&bundle)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if spawned.is_ok() {
                app.exit(0);
                return;
            }
        }
        app.restart();
    }
}

/// Why an update has to wait, if it does: relaunching would cut off work in progress.
fn busy_reason(app: &AppHandle) -> Option<&'static str> {
    if app
        .try_state::<Meetings>()
        .is_some_and(|m| m.is_recording())
    {
        return Some("Vyrra is taking meeting notes. Update after the meeting.");
    }
    if app.try_state::<Dictation>().is_some_and(|d| d.busy()) {
        return Some("Vyrra is dictating or setting up a speech model. Update when it's done.");
    }
    if app.try_state::<Writing>().is_some_and(|w| w.active()) {
        return Some(
            "Vyrra is writing notes or downloading its writing model. Update when it's done.",
        );
    }
    None
}

fn explain(error: &Error) -> &'static str {
    use std::io::ErrorKind;
    match error {
        Error::Reqwest(_) | Error::Network(_) | Error::Http(_) => {
            "Couldn't reach the update server. Check your internet connection and try again."
        }
        Error::TargetNotFound(_)
        | Error::TargetsNotFound(_)
        | Error::UnsupportedArch
        | Error::UnsupportedOs => {
            "There's no automatic update for this Mac. Get the latest version from the Releases page."
        }
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => {
            "The download didn't match Vyrra's signature, so it wasn't installed."
        }
        Error::Io(e)
            if matches!(
                e.kind(),
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            "Vyrra couldn't replace itself. Move Vyrra Desktop to your Applications folder, open it from there and try again."
        }
        Error::AuthenticationFailed => {
            "Replacing the app needs your Mac password. Try again and enter it when asked."
        }
        Error::ReleaseNotFound
        | Error::Serialization(_)
        | Error::Semver(_)
        | Error::UrlParse(_)
        | Error::InvalidUpdaterFormat => {
            "The update information couldn't be read. Try again later, or get the latest version from the Releases page."
        }
        _ => {
            "The update didn't finish. Try again, or get the latest version from the Releases page."
        }
    }
}

#[tauri::command]
pub fn update_status(state: State<'_, Updates>) -> Status {
    state.snapshot()
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Status {
    let state = app.state::<Updates>().inner().clone();
    state.check(&app, false).await;
    state.snapshot()
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> Status {
    let state = app.state::<Updates>().inner().clone();
    state.install(&app).await;
    state.snapshot()
}

/// Opens the installed update now, once nothing is recording.
#[tauri::command]
pub fn update_restart(app: AppHandle, state: State<'_, Updates>) -> Status {
    let installed = state.lock().phase == Phase::Installed;
    if installed {
        match busy_reason(&app) {
            Some(reason) => state.fail(reason),
            None => state.relaunch(&app),
        }
    }
    state.snapshot()
}

#[tauri::command]
pub fn update_set_auto(state: State<'_, Updates>, auto: bool) -> Status {
    state.lock().auto = auto;
    state.persist();
    state.snapshot()
}

#[tauri::command]
pub fn update_open_releases() {
    let _ = open::that_detached(RELEASES);
}

pub fn setup(app: &AppHandle) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let state = Updates::new(
        app.path().app_local_data_dir()?.join(FILE),
        app.package_info().version.to_string(),
    );
    app.manage(state.clone());
    if SUPPORTED && !cfg!(debug_assertions) {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            loop {
                if state.due(now()) {
                    tauri::async_runtime::block_on(state.check(&app, true));
                }
                std::thread::sleep(WAKE);
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_default_to_automatic_checks_and_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        assert_eq!(load(&file), Saved::default());
        assert!(Saved::default().auto);
        let saved = Saved {
            auto: false,
            checked_at: Some(42),
        };
        save(&file, saved).unwrap();
        assert_eq!(load(&file), saved);
        fs::write(&file, b"{not json").unwrap();
        assert_eq!(load(&file), Saved::default());
    }

    #[test]
    fn automatic_checks_wait_twelve_hours_and_respect_the_switch() {
        let dir = tempfile::tempdir().unwrap();
        let updates = Updates::new(dir.path().join(FILE), "0.2.0".into());
        let at = 1_000_000_000_000;
        assert!(updates.due(at), "never checked");
        updates.lock().checked_at = Some(at - CHECK_EVERY_MS + 1);
        assert!(!updates.due(at), "checked recently");
        updates.lock().checked_at = Some(at - CHECK_EVERY_MS);
        assert!(updates.due(at));
        updates.lock().phase = Phase::Downloading;
        assert!(!updates.due(at), "an update is already downloading");
        updates.lock().phase = Phase::UpToDate;
        updates.lock().auto = false;
        assert!(!updates.due(at), "automatic checks are off");
    }

    #[test]
    fn status_speaks_the_frontend_shape() {
        let dir = tempfile::tempdir().unwrap();
        let updates = Updates::new(dir.path().join(FILE), "0.2.0".into());
        updates.lock().phase = Phase::UpToDate;
        let json = serde_json::to_value(updates.snapshot()).unwrap();
        assert_eq!(json["phase"], "upToDate");
        assert_eq!(json["current"], "0.2.0");
        assert_eq!(json["supported"], SUPPORTED);
        assert_eq!(json["auto"], true);
        assert!(json["checkedAt"].is_null());
    }

    #[test]
    fn only_one_update_action_runs_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let updates = Updates::new(dir.path().join(FILE), "0.2.0".into());
        let job = updates.job();
        assert!(job.is_some());
        assert!(updates.job().is_none());
        drop(job);
        assert!(updates.job().is_some());
    }

    #[test]
    fn errors_read_as_next_steps() {
        assert!(explain(&Error::TargetsNotFound(vec![])).contains("Releases page"));
        assert!(
            explain(&Error::Io(std::io::ErrorKind::PermissionDenied.into()))
                .contains("Applications folder")
        );
        assert!(explain(&Error::MissingSignedVersion).contains("signature"));
        assert!(explain(&Error::ReleaseNotFound).contains("couldn't be read"));
    }
}
