use std::{
    fs::{self, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use tauri::{AppHandle, Manager, State, Window};

const PENDING: &str = "desktop-setup-pending";
const COMPLETE: &str = "desktop-setup-complete";
const UNAVAILABLE: &str = "Vyrra could not read or save setup on this Mac.";

pub struct FirstRun(Result<Option<PathBuf>, &'static str>);

fn prepare(dir: &Path) -> io::Result<PathBuf> {
    let marker = dir.join(PENDING);
    fs::create_dir_all(dir)?;
    // An empty data folder belongs to a fresh install. An existing workspace keeps its flow.
    if fs::read_dir(dir)?.next().transpose()?.is_none() {
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&marker)?;
    }
    Ok(marker)
}

pub fn initialize(app: &AppHandle) {
    let marker = if cfg!(target_os = "macos") {
        app.path()
            .app_local_data_dir()
            .map_err(|_| UNAVAILABLE)
            .and_then(|dir| prepare(&dir).map(Some).map_err(|_| UNAVAILABLE))
    } else {
        Ok(None)
    };
    app.manage(FirstRun(marker));
}

#[tauri::command]
pub fn first_run_required(
    window: Window,
    state: State<'_, FirstRun>,
) -> Result<bool, &'static str> {
    if window.label() != "main" {
        return Ok(false);
    }
    let Some(marker) = state.inner().0.as_ref().map_err(|error| *error)? else {
        return Ok(false);
    };
    let pending = marker.try_exists().map_err(|_| UNAVAILABLE)?;
    let complete = marker
        .with_file_name(COMPLETE)
        .try_exists()
        .map_err(|_| UNAVAILABLE)?;
    Ok(pending && !complete)
}

#[tauri::command]
pub fn first_run_complete(window: Window, state: State<'_, FirstRun>) -> Result<(), &'static str> {
    if window.label() != "main" {
        return Err(UNAVAILABLE);
    }
    if let Some(marker) = state.inner().0.as_ref().map_err(|error| *error)? {
        match fs::rename(marker, marker.with_file_name(COMPLETE)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(UNAVAILABLE),
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn first_run_microphone(window: Window) -> Result<(), &'static str> {
    if window.label() != "main" {
        return Err("Open Vyrra to set up the microphone.");
    }
    #[cfg(target_os = "macos")]
    {
        tauri::async_runtime::spawn_blocking(crate::dictation::audio::authorize_microphone)
            .await
            .map_err(|_| "Vyrra could not check microphone access.")?
    }
    #[cfg(not(target_os = "macos"))]
    Err("Open your system privacy settings to allow microphone access.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_install_shows_setup_until_it_is_completed() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("vyrra");
        let marker = prepare(&dir).unwrap();
        assert!(marker.exists());
        assert!(prepare(&dir).unwrap().exists());

        fs::rename(&marker, dir.join(COMPLETE)).unwrap();
        assert!(!prepare(&dir).unwrap().exists());
    }

    #[test]
    fn an_existing_workspace_does_not_show_setup() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("updates-v1.json"), "{}").unwrap();
        assert!(!prepare(dir.path()).unwrap().exists());
    }
}
