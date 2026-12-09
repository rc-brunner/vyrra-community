mod dictation;
mod first_run;
mod json_file;
mod meetings;
mod native;
mod runtime;
mod shortcuts;
mod updates;

use native::{NativeActionState, native_permission_status, quick_clip, request_native_permission};
use runtime::runtime_status;
use shortcuts::{
    activate_native_shortcuts, configure_native_shortcuts, native_shortcut_configuration,
};
use std::time::{Duration, Instant};

/// How long quitting waits for a note to save its last words.
const QUIT_WAIT: Duration = Duration::from_secs(3);

/// Ends what is running before the process goes. Quitting from the menu or the Dock closes no
/// window first, so this is where every quit passes. One restart goes around it: the one after
/// an update when the helper that reopens the app could not start. Tauri runs that without
/// this event when asked on the main thread, and it is refused while anything is running.
fn wind_down(app: &tauri::AppHandle) {
    use tauri::Manager;
    let deadline = Instant::now() + QUIT_WAIT;
    if let Some(state) = app.try_state::<dictation::Dictation>() {
        state.cancel();
    }
    if let Some(state) = app.try_state::<meetings::Meetings>() {
        state.shutdown();
        // A note keeps what it heard. Its last chunks are decoded and saved first.
        while state.is_recording() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    dictation::retire(deadline);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    dictation::prepare();
    let native_state = NativeActionState::default();
    let startup_state = native_state.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(native_state)
        .on_window_event(|window, event| {
            use tauri::Manager;
            if window.label() == meetings::PANEL
                && let tauri::WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                let _ = window.hide();
                return;
            }
            if window.label() == "main"
                && matches!(event, tauri::WindowEvent::CloseRequested { .. })
            {
                if let Some(state) = window.try_state::<meetings::Meetings>() {
                    state.shutdown();
                }
                if let Some(panel) = window.get_webview_window(meetings::PANEL) {
                    let _ = panel.destroy();
                }
                if let Some(state) = window.try_state::<dictation::Dictation>() {
                    state.cancel();
                }
                if let Some(panel) = window.get_webview_window("indicator") {
                    let _ = panel.destroy();
                }
            }
        })
        .setup(move |app| {
            first_run::initialize(app.handle());
            shortcuts::initialize_native_shortcuts(app.handle(), &startup_state);
            dictation::setup(app.handle())?;
            meetings::setup(app.handle())?;
            updates::setup(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            meetings::calendar::meeting_calendar,
            meetings::meeting_list,
            meetings::meeting_profile,
            meetings::meeting_auto_notes,
            meetings::meeting_picture,
            meetings::meeting_key,
            meetings::meeting_schedule,
            meetings::meeting_action,
            meetings::meeting_stop_active,
            meetings::meeting_indicator_phase,
            meetings::calendar::meeting_upcoming,
            meetings::meeting_start,
            meetings::meeting_pause,
            meetings::meeting_active,
            meetings::meeting_update,
            meetings::meeting_summarize,
            meetings::meeting_ask,
            meetings::meeting_focus,
            meetings::meeting_note,
            meetings::meeting_panel,
            meetings::meeting_panel_pin,
            meetings::meeting_open_link,
            meetings::meeting_open_settings,
            meetings::meeting_repair_audio,
            meetings::meeting_audio_access,
            runtime_status,
            first_run::first_run_required,
            first_run::first_run_complete,
            first_run::first_run_microphone,
            native::open_feedback_board,
            native_permission_status,
            request_native_permission,
            quick_clip,
            native_shortcut_configuration,
            configure_native_shortcuts,
            activate_native_shortcuts,
            dictation::writing::writing_status,
            dictation::writing::writing_install,
            dictation::writing::writing_remove,
            dictation::writing::writing_cancel,
            dictation::writing::writing_run,
            dictation::feedback::dictation_preview_sound,
            dictation::feedback::dictation_set_feedback,
            dictation::feedback::panel_sound,
            dictation::dictation_status,
            dictation::dictation_install,
            dictation::catalog::dictation_models,
            dictation::catalog::dictation_select_model,
            dictation::catalog::dictation_remove_model,
            dictation::catalog::dictation_cancel_setup,
            dictation::catalog::model_source,
            dictation::hotkeys::dictation_hotkeys,
            dictation::hotkeys::dictation_set_hotkeys,
            dictation::dictation_import,
            dictation::dictation_action,
            dictation::dictation_options,
            dictation::dictation_languages,
            dictation::dictation_export,
            dictation::dictation_set_options,
            dictation::dictation_entries,
            dictation::dictation_save,
            dictation::dictation_mark,
            dictation::dictation_delete,
            updates::update_status,
            updates::update_check,
            updates::update_install,
            updates::update_restart,
            updates::update_set_auto,
            updates::update_open_releases
        ])
        .build(tauri::generate_context!())
        .expect("Vyrra Desktop failed to start")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                wind_down(app);
            }
        });
}
