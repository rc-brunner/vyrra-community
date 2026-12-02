use super::{Event, Result};
#[cfg(target_os = "macos")]
fn read(all: bool, prompt: bool) -> Result<Vec<Event>> {
    use std::ffi::{CStr, c_char};
    unsafe extern "C" {
        fn vyrra_calendar_calls(prompt: bool) -> *mut c_char;
        fn vyrra_calendar_events(prompt: bool) -> *mut c_char;
        fn vyrra_calendar_free(bytes: *mut c_char);
    }
    let raw = unsafe {
        if all {
            vyrra_calendar_events(prompt)
        } else {
            vyrra_calendar_calls(prompt)
        }
    };
    if raw.is_null() {
        return Err("Allow Calendar access in System Settings, or import a calendar file.");
    }
    let data = unsafe { CStr::from_ptr(raw) };
    let events = serde_json::from_slice::<Vec<Event>>(data.to_bytes());
    unsafe { vyrra_calendar_free(raw) };
    events.map_err(|_| "The calendar could not be read.")
}
#[cfg(target_os = "macos")]
pub(super) fn calls(prompt: bool) -> Result<Vec<Event>> {
    let mut items = read(false, prompt)?;
    items.retain(|e| super::valid_link(&e.url));
    items.sort_by_key(|e| e.start_ms);
    let mut seen = std::collections::HashSet::new();
    items.retain(|e| seen.insert(e.uid.clone()));
    Ok(items)
}
/// Events in progress or coming up soon, for one-click notes. Unsupported links are dropped, never the event.
#[cfg(target_os = "macos")]
pub(super) fn upcoming(prompt: bool) -> Result<Vec<Event>> {
    let mut items = read(true, prompt)?;
    for e in &mut items {
        if !super::valid_link(&e.url) {
            e.url.clear();
        }
        e.title = e.title.chars().take(200).collect();
    }
    items.sort_by_key(|e| e.start_ms);
    let mut seen = std::collections::HashSet::new();
    items.retain(|e| seen.insert(e.uid.clone()));
    Ok(items)
}
#[cfg(not(target_os = "macos"))]
pub(super) fn calls(_: bool) -> Result<Vec<Event>> {
    Err("Import an .ics calendar file on this computer.")
}
#[cfg(not(target_os = "macos"))]
pub(super) fn upcoming(_: bool) -> Result<Vec<Event>> {
    Err("Calendar suggestions are available on macOS.")
}
#[tauri::command]
pub async fn meeting_calendar() -> Result<Vec<Event>> {
    super::work(|| calls(true)).await
}
#[tauri::command]
pub async fn meeting_upcoming(prompt: bool) -> Result<Vec<Event>> {
    super::work(move || upcoming(prompt)).await
}
