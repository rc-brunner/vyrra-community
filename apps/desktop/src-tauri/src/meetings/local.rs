use super::{
    Live, Meetings, Plan, Result,
    transcript::{self, Line, RATE, Who},
};
use crate::dictation::{Dictation, audio::Microphone, catalog::MeetingDecoder};
use std::{
    sync::{atomic::Ordering, mpsc},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, PhysicalPosition};

/// Every application's sound output except Vyrra's own.
pub const SYSTEM: &str = "system";

pub fn sources() -> Vec<(&'static str, &'static str)> {
    #[cfg(target_os = "macos")]
    {
        vec![
            (SYSTEM, "All system audio"),
            ("us.zoom.xos", "Zoom"),
            ("com.google.Chrome", "Google Chrome"),
            ("com.apple.Safari", "Safari"),
            ("com.microsoft.edgemac", "Microsoft Edge"),
            ("com.microsoft.teams2", "Microsoft Teams"),
        ]
    }
    #[cfg(target_os = "windows")]
    {
        vec![(SYSTEM, "System audio · all apps")]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        vec![]
    }
}
#[cfg(target_os = "macos")]
struct RemoteAudio(std::ptr::NonNull<std::ffi::c_void>);
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn vyrra_meeting_audio_open(
        id: *const std::ffi::c_char,
        refused: *mut bool,
    ) -> *mut std::ffi::c_void;
    fn vyrra_meeting_audio_read(
        handle: *mut std::ffi::c_void,
        dest: *mut f32,
        capacity: i32,
    ) -> i32;
    fn vyrra_meeting_audio_close(handle: *mut std::ffi::c_void);
}
/// Shown when macOS turns the capture down. macOS keeps this permission against the signature of
/// the copy that first asked for it, so a copy signed differently is refused without a prompt
/// while its switch still shows on. The note view matches the setting's name to offer the repair.
#[cfg(any(test, target_os = "macos"))]
const AUDIO_REFUSED: &str = "Vyrra can only hear your microphone, so the other people on this call are missing from these notes. macOS isn’t letting Vyrra record your Mac’s audio, even if Screen & System Audio Recording looks switched on.";
/// Why only the microphone is being recorded.
#[cfg(any(test, target_os = "macos"))]
fn capture_warning(source: &str, refused: bool) -> &'static str {
    if refused {
        AUDIO_REFUSED
    } else if source == SYSTEM {
        "Vyrra can only hear your microphone, so the other people on this call are missing from these notes. Your Mac’s audio couldn’t be recorded this time. Stop these notes and start new ones to try again."
    } else {
        "Vyrra can only hear your microphone, not the meeting app. Open the meeting app first, then start new notes."
    }
}
#[cfg(target_os = "macos")]
impl RemoteAudio {
    fn open(source: &str) -> Result<Self> {
        let id = std::ffi::CString::new(source).map_err(|_| "Unknown meeting audio source.")?;
        let mut refused = false;
        // Swift retains the stream until Drop on this same worker.
        let handle = unsafe { vyrra_meeting_audio_open(id.as_ptr(), &mut refused) };
        let opened = std::ptr::NonNull::new(handle).map(Self);
        // A failure that isn't a refusal, such as a meeting app that isn't open, says nothing
        // about access.
        if opened.is_some() || refused {
            super::system_audio_answered(opened.is_some());
        }
        opened.ok_or_else(|| capture_warning(source, refused))
    }
    fn drain(&self) -> Result<Vec<f32>> {
        let mut samples = vec![0.0; 16000 * 120];
        let n = unsafe {
            vyrra_meeting_audio_read(self.0.as_ptr(), samples.as_mut_ptr(), samples.len() as i32)
        };
        if n < 0 {
            return Err("Meeting audio was interrupted.");
        }
        samples.truncate(n as usize);
        Ok(samples)
    }
}
#[cfg(target_os = "macos")]
impl Drop for RemoteAudio {
    fn drop(&mut self) {
        unsafe { vyrra_meeting_audio_close(self.0.as_ptr()) };
    }
}
#[cfg(not(target_os = "macos"))]
struct RemoteAudio(Microphone);
#[cfg(not(target_os = "macos"))]
impl RemoteAudio {
    fn open(_source: &str) -> Result<Self> {
        #[cfg(target_os = "windows")]
        {
            Microphone::loopback().map(Self)
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err("Local meeting audio is unavailable on this platform.")
        }
    }
    fn drain(&self) -> Result<Vec<f32>> {
        self.0.drain()
    }
}
fn launch(url: &str, source: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let mut open = std::process::Command::new("/usr/bin/open");
        if source != SYSTEM {
            open.args(["-b", source]);
        }
        if open.arg(url).status().is_ok_and(|s| s.success()) {
            return Ok(());
        }
        Err("The selected meeting application could not open the call.")
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = source;
        open::that_detached(url).map_err(|_| "The meeting link could not be opened.")
    }
}

/// The always-on-top notes pill sits in the top-right corner, clear of the dictation indicator.
fn show_indicator(app: &AppHandle) -> Result<()> {
    let panel = app
        .get_webview_window("meeting-indicator")
        .ok_or("The meeting indicator is unavailable.")?;
    let monitor = panel
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let frame = monitor.work_area();
        let scale = monitor.scale_factor();
        let width = (304.0 * scale) as i32;
        let margin = (14.0 * scale) as i32;
        let _ = panel.set_position(PhysicalPosition::new(
            frame.position.x + frame.size.width as i32 - width - margin,
            frame.position.y + margin,
        ));
    }
    panel
        .show()
        .map_err(|_| "The visible meeting indicator could not open.")
}

struct Chunk {
    who: Who,
    start: usize,
    pcm: Vec<f32>,
}

struct Track {
    who: Who,
    pcm: Vec<f32>,
    start: usize,
    level: f32,
}
impl Track {
    fn new(who: Who) -> Self {
        Self {
            who,
            pcm: Vec::new(),
            start: 0,
            level: 0.0,
        }
    }
    fn push(&mut self, samples: &[f32], recorded: Duration) {
        self.level = transcript::peak(samples).max(self.level * 0.6);
        self.pcm.extend_from_slice(samples);
        // A source can go quiet without delivering silence. Keep both speakers on one clock.
        let expected = (recorded.as_secs_f64() * RATE as f64) as usize;
        let have = self.start + self.pcm.len();
        if expected > have + RATE {
            self.pcm.resize(self.pcm.len() + expected - have, 0.0);
        }
    }
    /// The next chunk to decode, or the remainder when `all` is set. Silent chunks are skipped.
    fn take(&mut self, all: bool) -> Option<Chunk> {
        let cut = if all {
            (!self.pcm.is_empty()).then_some(self.pcm.len())
        } else {
            transcript::split_point(&self.pcm)
        }?;
        let rest = self.pcm.split_off(cut);
        let pcm = std::mem::replace(&mut self.pcm, rest);
        let start = self.start;
        self.start += pcm.len();
        transcript::has_speech(&pcm).then_some(Chunk {
            who: self.who,
            start,
            pcm,
        })
    }
}

/// Decodes chunks in order and saves the growing transcript after each one.
fn decode(state: Meetings, key: String, decoder: MeetingDecoder, chunks: mpsc::Receiver<Chunk>) {
    let mut lines: Vec<Line> = Vec::new();
    for chunk in chunks {
        state.update_live(|l| l.backlog = l.backlog.saturating_sub(1));
        let text = match decoder.transcribe(&chunk.pcm) {
            Ok(text) => text,
            Err("No speech was detected.") => continue,
            Err(error) => {
                state.update_live(|l| l.warning = Some(error.into()));
                continue;
            }
        };
        let Some(text) = transcript::clean(&text) else {
            continue;
        };
        transcript::add(
            &mut lines,
            Line {
                who: chunk.who,
                start: chunk.start,
                end: chunk.start + chunk.pcm.len(),
                text,
            },
        );
        let rendered = transcript::render(&lines);
        let _ = state.change(&key, |p| {
            p.transcript = rendered;
            Ok(())
        });
    }
}

const SILENCE_LIMIT: Duration = Duration::from_secs(20 * 60);

pub fn run(app: &AppHandle, state: &Meetings, plan: &Plan) -> Result<()> {
    let decoder = app.state::<Dictation>().meeting_decoder()?;
    show_indicator(app)?;
    let key = plan.key.as_str();
    if !plan.adhoc && !plan.event.url.is_empty() {
        launch(&plan.event.url, &plan.source)?;
        // Wait for the chosen application to open. The always-on-top stop control is already visible.
        for _ in 0..12 {
            if state.stop.load(Ordering::Acquire) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    let mut warnings: Vec<&'static str> = Vec::new();
    let mut mic = match Microphone::open() {
        Ok(mic) => Some(mic),
        Err(error) => {
            warnings.push(error);
            None
        }
    };
    if state.stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let source = if plan.source.is_empty() {
        SYSTEM
    } else {
        plan.source.as_str()
    };
    let mut remote = match RemoteAudio::open(source) {
        Ok(remote) => Some(remote),
        Err(error) => {
            warnings.push(error);
            None
        }
    };
    if mic.is_none() && remote.is_none() {
        return Err(warnings
            .first()
            .copied()
            .unwrap_or("Meeting audio is unavailable."));
    }
    let warning = warnings.last().map(|w| w.to_string());
    state.change(key, |p| {
        p.phase = "taking_notes".into();
        p.started_ms = super::now();
        p.error = warning.clone();
        Ok(())
    })?;
    let mic_only = remote.is_none();
    state.update_live(|l| {
        l.phase = "taking_notes".into();
        l.warning = warning.clone();
        l.mic_only = mic_only;
    });
    let (send, chunks) = mpsc::channel();
    let worker = {
        let (state, key) = (state.clone(), key.to_owned());
        std::thread::spawn(move || decode(state, key, decoder, chunks))
    };
    let (mut me, mut them) = (Track::new(Who::Me), Track::new(Who::Them));
    let mut recorded = Duration::ZERO;
    let mut tick = Instant::now();
    let mut saved = Instant::now();
    let mut heard = Instant::now();
    let mut paused = false;
    let mut stopped_for: Option<&'static str> = None;
    loop {
        std::thread::sleep(Duration::from_millis(200));
        let elapsed = tick.elapsed();
        tick = Instant::now();
        if state.stop.load(Ordering::Acquire) || state.quit.load(Ordering::Acquire) {
            break;
        }
        if !plan.adhoc && plan.event.end_ms > 0 && super::now() >= plan.event.end_ms {
            break;
        }
        let want_pause = state.paused.load(Ordering::Acquire);
        if want_pause != paused {
            paused = want_pause;
            if let Some(m) = &mic {
                let _ = if paused { m.pause() } else { m.resume() };
            }
            if paused {
                // Show what was said so far while notes are paused.
                for track in [&mut me, &mut them] {
                    if let Some(chunk) = track.take(true) {
                        state.update_live(|l| l.backlog += 1);
                        let _ = send.send(chunk);
                    }
                }
            }
            heard = Instant::now();
            let phase = if paused { "paused" } else { "taking_notes" };
            let _ = state.change(key, |p| {
                p.phase = phase.into();
                Ok(())
            });
            state.update_live(|l| {
                l.phase = phase.into();
                l.paused = paused;
                l.me = 0.0;
                l.them = 0.0;
            });
        }
        let mine = match mic.as_ref().map(Microphone::drain) {
            Some(Ok(samples)) => samples,
            Some(Err(error)) => {
                mic = None;
                state.update_live(|l| l.warning = Some(error.into()));
                Vec::new()
            }
            None => Vec::new(),
        };
        let theirs = match remote.as_ref().map(RemoteAudio::drain) {
            Some(Ok(samples)) => samples,
            Some(Err(error)) => {
                remote = None;
                state.update_live(|l| {
                    l.warning = Some(error.into());
                    l.mic_only = true;
                });
                // Keep the reason with the note, so it still says why the rest has one side.
                let _ = state.change(key, |p| {
                    p.error = Some(error.into());
                    Ok(())
                });
                Vec::new()
            }
            None => Vec::new(),
        };
        if mic.is_none() && remote.is_none() {
            stopped_for = Some("Notes stopped because the audio devices disconnected.");
            break;
        }
        if paused {
            continue;
        }
        recorded += elapsed;
        if transcript::has_sound(&mine) || transcript::has_sound(&theirs) {
            heard = Instant::now();
        } else if heard.elapsed() >= SILENCE_LIMIT {
            stopped_for = Some("Notes stopped after 20 minutes of silence.");
            break;
        }
        if mic.is_some() {
            me.push(&mine, recorded);
        }
        if remote.is_some() {
            them.push(&theirs, recorded);
        }
        for track in [&mut me, &mut them] {
            if let Some(chunk) = track.take(false) {
                state.update_live(|l| l.backlog += 1);
                let _ = send.send(chunk);
            }
        }
        let ms = recorded.as_millis() as u64;
        state.update_live(|l| {
            l.elapsed_ms = ms;
            l.me = me.level;
            l.them = them.level;
        });
        if saved.elapsed() >= Duration::from_secs(5) {
            saved = Instant::now();
            let _ = state.change(key, |p| {
                p.duration_ms = ms;
                Ok(())
            });
        }
    }
    drop((mic, remote));
    for track in [&mut me, &mut them] {
        if let Some(chunk) = track.take(true) {
            state.update_live(|l| l.backlog += 1);
            let _ = send.send(chunk);
        }
    }
    drop(send);
    let ms = recorded.as_millis() as u64;
    let _ = state.change(key, |p| {
        p.phase = "processing".into();
        p.duration_ms = ms;
        if let Some(reason) = stopped_for {
            // An earlier warning, such as losing the call's audio, stays in front of why notes ended.
            p.error = Some(match p.error.take() {
                Some(earlier) => format!("{earlier} {reason}"),
                None => reason.into(),
            });
        }
        Ok(())
    });
    state.update_live(|l| {
        l.phase = "processing".into();
        l.paused = false;
        l.me = 0.0;
        l.them = 0.0;
    });
    let _ = worker.join();
    Ok(())
}

impl Meetings {
    pub(super) fn update_live(&self, f: impl FnOnce(&mut Live)) {
        if let Some(live) = self.live.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
            f(live);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_refusal_by_macos_points_to_the_privacy_setting() {
        // The note view offers the repair when a warning names the setting, so no other warning may.
        let setting = "Screen & System Audio Recording";
        for source in [SYSTEM, "us.zoom.xos"] {
            assert!(capture_warning(source, true).contains(setting));
            assert!(!capture_warning(source, false).contains(setting));
            assert!(
                capture_warning(source, false).starts_with("Vyrra can only hear your microphone")
            );
        }
        assert_ne!(
            capture_warning(SYSTEM, false),
            capture_warning("us.zoom.xos", false)
        );
    }
}
