use super::{
    Live, LiveLine, Meetings, Plan, Result,
    transcript::{self, Line, RATE, Who},
};
use crate::dictation::{Dictation, audio::Microphone, catalog::MeetingDecoder};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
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
        again: bool,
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
/// Shown while the call's audio is being opened again. macOS ends a capture when its capture
/// service restarts, which it can do in the middle of a call.
#[cfg(any(test, target_os = "macos"))]
const AUDIO_INTERRUPTED: &str = "Meeting audio was interrupted.";
/// Shown after the capture was ended from the macOS menu bar. Vyrra does not start it again.
#[cfg(any(test, target_os = "macos"))]
const AUDIO_ENDED: &str =
    "The call’s audio was turned off in macOS. Start new notes to record it again.";
/// Why only the microphone is being recorded.
#[cfg(any(test, target_os = "macos"))]
fn capture_warning(source: &str, refused: bool) -> &'static str {
    if refused {
        AUDIO_REFUSED
    } else if source == SYSTEM {
        "Vyrra can only hear your microphone this time. Start new notes to try again."
    } else {
        "Vyrra can only hear your microphone, not the meeting app. Open the meeting app first, then start new notes."
    }
}
/// The Swift object keeps its samples behind a lock and belongs to no thread: it is opened on
/// one, read on another and closed on a third.
#[cfg(target_os = "macos")]
unsafe impl Send for RemoteAudio {}
#[cfg(target_os = "macos")]
impl RemoteAudio {
    /// Whether opening the call's audio again can bring it back. Not after macOS refused it, which
    /// lasts until Vyrra is reopened, and not after the user turned it off.
    fn returns(error: &str) -> bool {
        error != AUDIO_REFUSED && error != AUDIO_ENDED
    }
    /// `again` is set when notes that already asked for the capture are opening it once more.
    /// Only ScreenCaptureKit's own word counts as a refusal then.
    fn open(source: &str, again: bool) -> Result<Self> {
        let id = std::ffi::CString::new(source).map_err(|_| "Unknown meeting audio source.")?;
        let mut refused = false;
        // Swift retains the stream until Drop.
        let handle = unsafe { vyrra_meeting_audio_open(id.as_ptr(), again, &mut refused) };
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
            return Err(if n == -2 {
                AUDIO_ENDED
            } else {
                AUDIO_INTERRUPTED
            });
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
    /// Whether opening the call's audio again can bring it back.
    fn returns(_error: &str) -> bool {
        cfg!(target_os = "windows")
    }
    fn open(_source: &str, _again: bool) -> Result<Self> {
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

/// Whether the notes pill has been put in its corner since Vyrra opened.
static PILL_PLACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The always-on-top notes pill first sits in the top-right corner, clear of the dictation
/// indicator. After that it stays wherever the user drags it, for as long as Vyrra runs.
fn show_indicator(app: &AppHandle) -> Result<()> {
    let panel = app
        .get_webview_window("meeting-indicator")
        .ok_or("The meeting indicator is unavailable.")?;
    let monitor = panel
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor
        && !PILL_PLACED.load(std::sync::atomic::Ordering::Acquire)
    {
        let frame = monitor.work_area();
        let scale = monitor.scale_factor();
        let width = panel
            .outer_size()
            .map(|size| size.width as i32)
            .unwrap_or((340.0 * scale) as i32);
        // The window has a clear edge 10 points wide around the pill, so the pill itself ends up 14
        // points from the screen's edges.
        let margin = (4.0 * scale) as i32;
        if panel
            .set_position(PhysicalPosition::new(
                frame.position.x + frame.size.width as i32 - width - margin,
                frame.position.y + margin,
            ))
            .is_ok()
        {
            PILL_PLACED.store(true, std::sync::atomic::Ordering::Release);
        }
    }
    panel
        .show()
        .map_err(|_| "The visible meeting indicator could not open.")
}

/// A stretch of one speaker's audio, placed in recorded time.
struct Chunk {
    who: Who,
    start: usize,
    pcm: Vec<f32>,
}

/// Work for the decoder, in the order it was cut.
enum Job {
    /// A finished chunk. Its words are saved. A chunk that ends mid-speech brings what its
    /// speaker has said since, as `Preview` would. Those words are on screen already, as the end
    /// of its provisional line, and decoding them with it keeps them there.
    Final(Chunk, Option<Chunk>),
    /// Everything a speaker has said since their last finished chunk. Its words are shown until
    /// that audio is saved.
    Preview(Chunk),
    /// A speaker's provisional line covered audio that turned out to hold no speech.
    Clear(Who),
}
impl Job {
    /// Whether this asks the decoder for a provisional line.
    fn looks(&self) -> bool {
        matches!(self, Job::Preview(_) | Job::Final(_, Some(_)))
    }
}

/// New audio a track gathers before its provisional line is decoded again.
const PREVIEW_STEP: usize = RATE * 4 / 5;
/// The shortest time between two provisional decodes.
const PREVIEW_EVERY: Duration = Duration::from_millis(700);
/// How long a provisional line waits for more to go on while nobody's language is known yet.
/// Whisper guesses the language badly from less.
const PREVIEW_UNSURE: usize = RATE * 2;
/// Speech a chunk needs before the language Whisper heard in it is used for provisional lines.
/// A chunk is seconds long whatever was said, and a single word in it tells Whisper little.
const SURE: usize = RATE * 2;
/// Saved lines the live view is sent along with the provisional ones. It reloads the saved
/// transcript on its own clock, and these cover the moment in between.
const RECENT: usize = 3;
/// How far back saved lines can share a second with a newer one. Far fewer chunks fit in one.
const ALIKE: usize = 8;

struct Track {
    who: Who,
    pcm: Vec<f32>,
    start: usize,
    level: f32,
    /// How much of `pcm` the last provisional decode covered.
    previewed: usize,
    /// Whether a provisional decode was sent for the audio now in `pcm`.
    shown: bool,
}
impl Track {
    fn new(who: Who) -> Self {
        Self {
            who,
            pcm: Vec::new(),
            start: 0,
            level: 0.0,
            previewed: 0,
            shown: false,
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
    /// Puts the clock of a track that holds nothing at `recorded`. Its source stopped and is
    /// back, and the time it missed is not silence to carry along.
    fn skip_to(&mut self, recorded: Duration) {
        if self.pcm.is_empty() {
            let now = (recorded.as_secs_f64() * RATE as f64) as usize;
            self.start = self.start.max(now);
        }
    }
    /// The next chunk to decode, or the remainder when `all` is set. A silent chunk is skipped,
    /// and takes back the provisional line its audio was given.
    fn take(&mut self, all: bool) -> Option<Job> {
        let cut = if all {
            (!self.pcm.is_empty()).then_some(self.pcm.len())
        } else {
            transcript::split_point(&self.pcm)
        }?;
        let rest = self.pcm.split_off(cut);
        let pcm = std::mem::replace(&mut self.pcm, rest);
        let start = self.start;
        self.start += pcm.len();
        self.previewed = 0;
        let shown = std::mem::take(&mut self.shown);
        if transcript::has_speech(&pcm) {
            let chunk = Chunk {
                who: self.who,
                start,
                pcm,
            };
            Some(Job::Final(chunk, None))
        } else {
            shown.then_some(Job::Clear(self.who))
        }
    }
    /// No sound has come in since the last look.
    fn quiet(&self) -> bool {
        !transcript::has_sound(&self.pcm[self.previewed..])
    }
    /// Everything said since the last chunk, once enough new sound has come in to be worth
    /// decoding again. The next chunk starts at the same moment and replaces what this shows.
    /// While the language is not `sure` the first look waits for more audio, and leaves the
    /// track as it was until then, so words too few to tell the language still get their look.
    fn preview(&mut self, sure: bool) -> Option<Chunk> {
        let enough = if sure { 0 } else { PREVIEW_UNSURE };
        if self.pcm.len() < (self.previewed + PREVIEW_STEP).max(enough) {
            return None;
        }
        let fresh = transcript::has_sound(&self.pcm[self.previewed..]);
        self.previewed = self.pcm.len();
        if !fresh || !transcript::has_speech(&self.pcm) {
            return None;
        }
        self.shown = true;
        Some(Chunk {
            who: self.who,
            start: self.start,
            pcm: self.pcm.clone(),
        })
    }
    /// Gives a chunk that was just cut a look at what its speaker has said since.
    fn follow(&mut self, job: Job, sure: bool) -> Job {
        match job {
            Job::Final(chunk, None) => Job::Final(chunk, self.preview(sure)),
            job => job,
        }
    }
}

/// What the decoder can take on besides the chunks it must save.
#[derive(Clone, Copy)]
struct Room {
    /// It is idle and its last provisional line is a while back, so one more may be asked for.
    look: bool,
    /// It is not behind, so a chunk may bring a look at what follows it.
    follow: bool,
    /// It knows what language to expect.
    sure: bool,
}

/// Both speakers' audio.
struct Tracks {
    me: Track,
    them: Track,
}
impl Tracks {
    fn new() -> Self {
        Self {
            me: Track::new(Who::Me),
            them: Track::new(Who::Them),
        }
    }
    /// What goes to the decoder after a tick's audio: each finished chunk, or else one
    /// provisional look when there is `room` for it. `gone` names the sources that have stopped,
    /// me then them. They can't finish their sentence, so what they left is decoded as it is.
    ///
    /// The call always goes first. A microphone often overhears the call from the speakers, and
    /// its words can only be told from that echo once the call's own words are known. So its
    /// provisional line waits until the call has nothing new.
    fn cut(&mut self, gone: [bool; 2], room: Room) -> Vec<Job> {
        let mut jobs: Vec<Job> = Vec::new();
        if let Some(mut job) = self.them.take(gone[1]) {
            if room.follow {
                job = self.them.follow(job, room.sure);
            }
            jobs.push(job);
        }
        if let Some(mut job) = self.me.take(gone[0]) {
            if room.follow && self.them.quiet() {
                job = self.me.follow(job, room.sure);
            }
            jobs.push(job);
        }
        if !jobs.is_empty() || !room.look {
            return jobs;
        }
        let chunk = match self.them.preview(room.sure) {
            Some(chunk) => Some(chunk),
            None if self.them.quiet() => self.me.preview(room.sure),
            None => None,
        };
        jobs.extend(chunk.map(Job::Preview));
        jobs
    }
    /// Everything not yet decoded, for a pause or the end of the notes.
    fn flush(&mut self) -> Vec<Job> {
        let none = Room {
            look: false,
            follow: false,
            sure: true,
        };
        self.cut([true, true], none)
    }
}

/// What the capture loop knows about the decoder, so provisional lines only use it while it has
/// nothing to save.
#[derive(Default)]
struct Pace {
    /// Jobs sent and not finished.
    waiting: AtomicUsize,
    /// How long the last decode took, in milliseconds.
    took_ms: AtomicU64,
    /// Whether the decoder knows what language to expect.
    sure: AtomicBool,
}
impl Pace {
    /// Time to leave between provisional decodes. A slow model or machine waits three decodes'
    /// worth, so most of its effort goes to the chunks that are saved.
    fn gap(&self) -> Duration {
        let took = self.took_ms.load(Ordering::Acquire);
        Duration::from_millis(took.saturating_mul(3)).max(PREVIEW_EVERY)
    }
    /// What the decoder can take on, `since` a provisional line was last asked for.
    fn room(&self, since: Duration) -> Room {
        let waiting = self.waiting.load(Ordering::Acquire);
        Room {
            look: waiting == 0 && since >= self.gap(),
            // The one job may be a look that is nearly done.
            follow: waiting <= 1,
            sure: self.sure.load(Ordering::Acquire),
        }
    }
}

fn slot(who: Who) -> usize {
    match who {
        Who::Me => 0,
        Who::Them => 1,
    }
}

/// The transcript as the decoder has it: the saved lines, and what each speaker is saying now.
#[derive(Default)]
struct Board {
    lines: Vec<Line>,
    /// Each speaker's provisional line: me, then them.
    soft: [Option<Line>; 2],
    /// The language each speaker was last heard in.
    heard: [Option<&'static str>; 2],
}
impl Board {
    /// The language to expect from a speaker: their own last one, or else the other side's.
    fn language(&self, who: Who) -> Option<&'static str> {
        self.heard[slot(who)].or(self.heard[1 - slot(who)])
    }
    /// Whether it is known what language to expect: the user chose one, or a speaker was heard.
    fn sure(&self, decoder: &MeetingDecoder) -> bool {
        !decoder.detects_language() || self.heard.iter().any(Option::is_some)
    }
    /// A finished chunk ends its speaker's provisional line, whether or not it held words.
    fn settle(&mut self, who: Who, line: Option<Line>) {
        self.soft[slot(who)] = None;
        let Some(line) = line else {
            return;
        };
        // The call's side of this moment may still be provisional. A microphone line that
        // repeats it is echo already, and would only be saved to be removed again.
        let unsaved: Vec<&Line> = self.soft[slot(Who::Them)].iter().collect();
        if line.who == Who::Them || !transcript::is_echo(&line, &unsaved) {
            transcript::add(&mut self.lines, line);
        }
    }
    /// The newest lines for the live view: the last saved ones in transcript order, then the
    /// provisional ones. A provisional microphone line that repeats the other side is echo, as
    /// it is among saved lines.
    fn live(&self) -> Vec<LiveLine> {
        let mut saved: Vec<&Line> = self.lines.iter().collect();
        saved.sort_by_key(|l| l.start);
        let recent = saved.len().saturating_sub(RECENT);
        let others: Vec<&Line> = self.lines.iter().chain(&self.soft[1]).collect();
        let soft = self
            .soft
            .iter()
            .flatten()
            .filter(|l| l.who == Who::Them || !transcript::is_soft_echo(l, &others));
        // Saved lines before `end` that read like `line` in the transcript: its speaker, in the
        // same second. Pausing can cut a chunk that short, and the next one starts right there.
        let alike = |line: &Line, end: usize| {
            saved[end.saturating_sub(ALIKE)..end]
                .iter()
                .filter(|l| l.who == line.who && l.start / RATE == line.start / RATE)
                .count()
        };
        saved[recent..]
            .iter()
            .enumerate()
            .map(|(i, l)| (*l, false, alike(l, recent + i)))
            .chain(soft.map(|l| (l, true, alike(l, saved.len()))))
            .map(|(l, soft, nth)| LiveLine {
                who: l.who.label(),
                time: transcript::clock(l.start),
                text: l.text.clone(),
                soft,
                nth,
            })
            .collect()
    }
}

/// A chunk's words as `clean` leaves them, and the language they were heard in. `None` when
/// nothing was said.
fn hear(
    decoder: &MeetingDecoder,
    pace: &Pace,
    chunk: &Chunk,
    hint: Option<&'static str>,
    clean: fn(&str) -> Option<String>,
) -> Result<Option<(String, Option<&'static str>)>> {
    let started = Instant::now();
    let heard = decoder.transcribe(&chunk.pcm, hint);
    pace.took_ms
        .store(started.elapsed().as_millis() as u64, Ordering::Release);
    match heard {
        Ok((text, language)) => Ok(clean(&text).map(|text| (text, language))),
        Err("No speech was detected.") => Ok(None),
        Err(error) => Err(error),
    }
}

fn line(chunk: &Chunk, text: String) -> Line {
    Line {
        who: chunk.who,
        start: chunk.start,
        end: chunk.start + chunk.pcm.len(),
        text,
    }
}

/// Whether a chunk held enough speech for Whisper to have told its language.
fn tells_language(pcm: &[f32]) -> bool {
    transcript::voiced(pcm) >= SURE
}

impl Board {
    /// A speaker's words so far, in the language expected of them. A look that fails is not
    /// worth a warning. The chunk that follows says why.
    fn look(&self, chunk: &Chunk, decoder: &MeetingDecoder, pace: &Pace) -> Option<Line> {
        let hint = self.language(chunk.who);
        let (text, _) = hear(decoder, pace, chunk, hint, transcript::clean_partial).ok()??;
        Some(line(chunk, text))
    }
    /// Does one job. `Ok(true)` when a line was saved, so the transcript has changed.
    fn apply(&mut self, job: Job, decoder: &MeetingDecoder, pace: &Pace) -> Result<bool> {
        match job {
            Job::Final(chunk, rest) => {
                let heard = hear(decoder, pace, &chunk, None, transcript::clean);
                let failed = heard.as_ref().err().copied();
                let saved = heard.ok().flatten().map(|(text, language)| {
                    if language.is_some() && tells_language(&chunk.pcm) {
                        self.heard[slot(chunk.who)] = language;
                    }
                    line(&chunk, text)
                });
                // Decoded before the chunk's line is saved, so the two reach the page together.
                let rest = rest.and_then(|rest| self.look(&rest, decoder, pace));
                let changed = saved.is_some();
                self.settle(chunk.who, saved);
                self.soft[slot(chunk.who)] = rest;
                failed.map_or(Ok(changed), Err)
            }
            Job::Preview(chunk) => {
                self.soft[slot(chunk.who)] = self.look(&chunk, decoder, pace);
                Ok(false)
            }
            Job::Clear(who) => {
                self.soft[slot(who)] = None;
                Ok(false)
            }
        }
    }
}

/// Decodes jobs in order. Saves the growing transcript after each chunk, and keeps the live
/// view's newest lines current after every job.
fn decode(
    state: Meetings,
    key: String,
    decoder: MeetingDecoder,
    jobs: mpsc::Receiver<Job>,
    pace: Arc<Pace>,
) {
    let mut board = Board::default();
    for job in jobs {
        if matches!(job, Job::Final(..)) {
            state.update_live(|l| l.backlog = l.backlog.saturating_sub(1));
        }
        match board.apply(job, &decoder, &pace) {
            Ok(true) => {
                let rendered = transcript::render(&board.lines);
                let _ = state.change(&key, |p| {
                    p.transcript = rendered;
                    Ok(())
                });
            }
            Ok(false) => {}
            Err(error) => state.update_live(|l| l.warning = Some(error.into())),
        }
        let lines = board.live();
        state.update_live(|l| l.lines = lines);
        pace.sure.store(board.sure(&decoder), Ordering::Release);
        pace.waiting.fetch_sub(1, Ordering::AcqRel);
    }
}

const SILENCE_LIMIT: Duration = Duration::from_secs(20 * 60);
/// How long notes go on with neither source. Both are being opened again meanwhile.
const GONE_LIMIT: Duration = Duration::from_secs(30);
/// An attempt to open a source that has not answered after this long is left behind.
const ATTEMPT_LIMIT: Duration = Duration::from_secs(20);
/// How many attempts may wait on the system at once. While it answers none of them, more would
/// only wait with them.
const ATTEMPTS_AT_ONCE: usize = 3;
/// How often one more attempt is made while that many wait. The system may answer a new one
/// though it never answers those.
const RETRY_STUCK: Duration = Duration::from_secs(5 * 60);
/// A source that has been open this long has settled. One that stops sooner is not opened again
/// every second.
const STEADY: Duration = Duration::from_secs(30);
const UNANSWERED: &str = "The audio device did not answer.";
/// How long a microphone that was being heard may give nothing before it counts as stopped. A
/// running microphone delivers silence too, many times a second.
const STALL: Duration = Duration::from_secs(3);
/// The same words the microphone uses when its device reports the disconnection itself.
const STALLED: &str = "The audio device disconnected.";

/// How long to wait before opening a source again: a second after it stops, then twice as long
/// after each attempt that fails or does not last, up to eight seconds.
fn patience(failures: u32) -> Duration {
    Duration::from_secs(1 << failures.min(3))
}

/// Opens a sound source again after it stopped. macOS's capture service can restart in the middle
/// of a call, and a headset can be switched off. Neither should cost the rest of the note.
///
/// Each attempt runs on its own thread. Opening can wait on the system, and the capture loop has
/// to go on reading the other source, and Stop.
struct Reopen<T> {
    open: Arc<dyn Fn() -> Result<T> + Send + Sync>,
    /// When the next attempt starts. None while the source is open, or will not come back.
    due: Option<Instant>,
    /// The attempt in progress, and when it began.
    attempt: Option<(mpsc::Receiver<Result<T>>, Instant)>,
    /// Attempts since the source last settled that failed, or opened it only briefly.
    failures: u32,
    /// Held by every attempt until it ends, the ones left behind too.
    running: Arc<()>,
    /// When the last attempt began.
    began: Option<Instant>,
}
impl<T: Send + 'static> Reopen<T> {
    fn new(open: impl Fn() -> Result<T> + Send + Sync + 'static) -> Self {
        Self {
            open: Arc::new(open),
            due: None,
            attempt: None,
            failures: 0,
            running: Arc::new(()),
            began: None,
        }
    }
    /// The source stopped at `now`. `steady` is whether it had settled. One that keeps stopping
    /// soon after it opens waits longer each time, like one that does not open.
    fn lost(&mut self, now: Instant, steady: bool) {
        self.failures = if steady {
            0
        } else {
            self.failures.saturating_add(1)
        };
        self.attempt = None;
        self.due = Some(now + patience(self.failures));
    }
    /// The source will not come back, so nothing more is tried.
    fn stop(&mut self) {
        self.due = None;
        self.attempt = None;
    }
    fn failed(&mut self, now: Instant) {
        self.failures = self.failures.saturating_add(1);
        self.due = Some(now + patience(self.failures));
    }
    /// Moves the attempts along. Gives the source once one has opened it, and the reason when
    /// one has failed.
    fn poll(&mut self, now: Instant) -> Option<Result<T>> {
        if let Some((answer, began)) = &self.attempt {
            let (result, late) = match answer.try_recv() {
                Ok(result) => (result, false),
                Err(mpsc::TryRecvError::Empty) if now.duration_since(*began) < ATTEMPT_LIMIT => {
                    return None;
                }
                // It hangs, or its thread died.
                Err(_) => (Err(UNANSWERED), true),
            };
            // A source the attempt opens after all is closed by its own thread when it finds
            // nobody waiting. One that arrives just now is closed away from this loop too.
            if let (true, Some((answer, _))) = (late, self.attempt.take()) {
                release(answer);
            }
            match result {
                Ok(_) => self.due = None,
                Err(_) => self.failed(now),
            }
            return Some(result);
        }
        // `running` counts this struct's own hold as well.
        let room = Arc::strong_count(&self.running) <= ATTEMPTS_AT_ONCE
            || self
                .began
                .is_none_or(|at| now.duration_since(at) >= RETRY_STUCK);
        if room && self.due.is_some_and(|due| now >= due) {
            let (send, answer) = mpsc::channel();
            let (open, running) = (self.open.clone(), self.running.clone());
            let attempt = std::thread::Builder::new()
                .name("vyrra-reopen".into())
                .spawn(move || {
                    let _ = send.send(open());
                    drop(running);
                });
            match attempt {
                Ok(_) => {
                    self.attempt = Some((answer, now));
                    self.began = Some(now);
                }
                Err(_) => self.failed(now),
            }
        }
        None
    }
}

/// Closes a source that stopped, away from the capture loop. Closing can wait on the system too.
fn release<T: Send + 'static>(source: T) {
    let _ = std::thread::Builder::new()
        .name("vyrra-close".into())
        .spawn(move || drop(source));
}

/// A source of one speaker's sound.
trait Sound: Send + 'static {
    /// What it heard since it was last asked. An error means it stopped.
    fn drain(&self) -> Result<Vec<f32>>;
}
impl Sound for Microphone {
    fn drain(&self) -> Result<Vec<f32>> {
        Microphone::drain(self)
    }
}
impl Sound for RemoteAudio {
    fn drain(&self) -> Result<Vec<f32>> {
        RemoteAudio::drain(self)
    }
}

/// What became of a source on one tick of the capture loop.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Turn {
    Same,
    /// It stopped, or the reason it is missing changed.
    Lost,
    /// It was opened again.
    Back,
}

/// One side of the conversation: its source while that is open, and otherwise why it is missing
/// and the attempts to open it again.
struct Side<T> {
    source: Option<T>,
    /// Why there is no source.
    missing: Option<&'static str>,
    /// When the source was last opened.
    opened: Instant,
    again: Reopen<T>,
    /// Whether opening the source again can help after this error.
    returns: fn(&str) -> bool,
    /// The last attempt was turned down for good, and that is being asked once more. A service
    /// that has just restarted may not give its last word first.
    doubted: bool,
    /// How long the source may give nothing, once it was heard, before it counts as stopped.
    /// None for a source that is quiet whenever nothing plays.
    stall: Option<Duration>,
    /// When the source last gave anything. None until it has, since it was opened or paused.
    heard: Option<Instant>,
}
impl<T: Sound> Side<T> {
    /// `first` is the source as the notes opened it, or why they could not.
    fn new(
        first: Result<T>,
        open: impl Fn() -> Result<T> + Send + Sync + 'static,
        returns: fn(&str) -> bool,
        now: Instant,
    ) -> Self {
        let mut again = Reopen::new(open);
        let (source, missing) = match first {
            Ok(source) => (Some(source), None),
            Err(error) => {
                if returns(error) {
                    again.lost(now, true);
                }
                (None, Some(error))
            }
        };
        Self {
            source,
            missing,
            opened: now,
            again,
            returns,
            doubted: false,
            stall: None,
            heard: None,
        }
    }
    /// For a source that delivers all the time while it runs, silence included. If it was heard
    /// and then gives nothing for `limit`, its device is gone. A device that is unplugged does
    /// not always say so: on macOS the default microphone just stops delivering.
    fn stalls_after(mut self, limit: Duration) -> Self {
        self.stall = Some(limit);
        self
    }
    /// The source is paused on purpose. Its silence counts again once it has been heard after
    /// the pause: a headset can take seconds to start delivering, then as when it is opened.
    fn rest(&mut self) {
        self.heard = None;
    }
    /// The source stopped at `now`. It is closed, and opened again unless the reason is final.
    fn lose(&mut self, error: &'static str, now: Instant) -> Turn {
        if let Some(source) = self.source.take() {
            release(source);
        }
        self.missing = Some(error);
        if (self.returns)(error) {
            let steady = now.duration_since(self.opened) >= STEADY;
            self.again.lost(now, steady);
        } else {
            self.again.stop();
        }
        Turn::Lost
    }
    /// What the source heard since the last tick, and whether it stopped or came back on this one.
    fn tick(&mut self, now: Instant) -> (Vec<f32>, Turn) {
        let mut turn = Turn::Same;
        if self.source.is_none() {
            match self.again.poll(now) {
                Some(Ok(source)) => {
                    self.source = Some(source);
                    self.missing = None;
                    self.opened = now;
                    self.doubted = false;
                    self.heard = None;
                    turn = Turn::Back;
                }
                // This answer is final once it is given twice in a row, and says more than that
                // the source stopped.
                Some(Err(error)) if !(self.returns)(error) => {
                    if std::mem::replace(&mut self.doubted, true) {
                        self.again.stop();
                        if self.missing != Some(error) {
                            self.missing = Some(error);
                            turn = Turn::Lost;
                        }
                    }
                }
                Some(Err(_)) => self.doubted = false,
                None => {}
            }
        }
        let heard = match &self.source {
            Some(source) => source.drain(),
            None => return (Vec::new(), turn),
        };
        match heard {
            Ok(samples) if !samples.is_empty() => {
                self.heard = Some(now);
                (samples, turn)
            }
            Ok(samples) => {
                let silent = self.heard.map(|at| now.duration_since(at));
                match (self.stall, silent) {
                    (Some(limit), Some(silent)) if silent >= limit => {
                        (Vec::new(), self.lose(STALLED, now))
                    }
                    _ => (samples, turn),
                }
            }
            Err(error) => (Vec::new(), self.lose(error, now)),
        }
    }
}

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
    let mic = Microphone::open();
    if state.stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let source = if plan.source.is_empty() {
        SYSTEM
    } else {
        plan.source.as_str()
    };
    let remote = RemoteAudio::open(source, false);
    if let (Err(error), Err(_)) = (&mic, &remote) {
        return Err(*error);
    }
    // A source that is missing, or stops later, is opened again while the notes run.
    let begun = Instant::now();
    let mut me = Side::new(mic, Microphone::open, |_| true, begun);
    if cfg!(target_os = "macos") {
        me = me.stalls_after(STALL);
    }
    let mut them = {
        let source = source.to_owned();
        let open = move || RemoteAudio::open(&source, true);
        Side::new(remote, open, RemoteAudio::returns, begun)
    };
    // The call's reason goes first: without it the notes hold one side of the conversation.
    let warning = them.missing.or(me.missing).map(str::to_owned);
    state.change(key, |p| {
        p.phase = "taking_notes".into();
        p.started_ms = super::now();
        p.error = warning.clone();
        Ok(())
    })?;
    let mic_only = them.source.is_none();
    state.update_live(|l| {
        l.phase = "taking_notes".into();
        l.warning = warning.clone();
        l.mic_only = mic_only;
    });
    let pace = Arc::new(Pace::default());
    pace.sure
        .store(Board::default().sure(&decoder), Ordering::Release);
    let (send, jobs) = mpsc::channel();
    let worker = {
        let (state, key, pace) = (state.clone(), key.to_owned(), pace.clone());
        std::thread::spawn(move || decode(state, key, decoder, jobs, pace))
    };
    let queue = |job: Job| {
        pace.waiting.fetch_add(1, Ordering::AcqRel);
        if matches!(job, Job::Final(..)) {
            state.update_live(|l| l.backlog += 1);
        }
        let _ = send.send(job);
    };
    let mut tracks = Tracks::new();
    // When a provisional line was last sent for decoding.
    let mut previewed = Instant::now();
    let mut recorded = Duration::ZERO;
    let mut tick = Instant::now();
    let mut saved = Instant::now();
    let mut heard = Instant::now();
    let mut paused = false;
    let mut stopped_for: Option<&'static str> = None;
    // Since when neither source has been open.
    let mut gone: Option<Instant> = None;
    // The reason last shown for a missing source.
    let mut shown = warning;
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
            if let Some(m) = &me.source {
                let _ = if paused { m.pause() } else { m.resume() };
            }
            if paused {
                // Show what was said so far while notes are paused.
                tracks.flush().into_iter().for_each(&queue);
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
        let now = Instant::now();
        if paused {
            me.rest();
        }
        let (mine, my_turn) = me.tick(now);
        let (theirs, their_turn) = them.tick(now);
        if my_turn == Turn::Back {
            if let (true, Some(m)) = (paused, &me.source) {
                let _ = m.pause();
            }
            tracks.me.skip_to(recorded);
        }
        if their_turn == Turn::Back {
            tracks.them.skip_to(recorded);
        }
        if my_turn != Turn::Same || their_turn != Turn::Same {
            let warning = them.missing.or(me.missing).map(str::to_owned);
            let mic_only = them.source.is_none();
            state.update_live(|l| {
                // A warning the decoder put up since is not taken down with the reason.
                if warning.is_some() || l.warning == shown {
                    l.warning = warning.clone();
                }
                l.mic_only = mic_only;
            });
            shown = warning.clone();
            // The reason stays with the note while it lasts, so a note that ends with one side
            // still says why.
            let _ = state.change(key, |p| {
                p.error = warning;
                Ok(())
            });
        }
        if me.source.is_some() || them.source.is_some() {
            gone = None;
        } else if now.duration_since(*gone.get_or_insert(now)) >= GONE_LIMIT {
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
        if me.source.is_some() {
            tracks.me.push(&mine, recorded);
        } else {
            tracks.me.level = 0.0;
        }
        if them.source.is_some() {
            tracks.them.push(&theirs, recorded);
        } else {
            tracks.them.level = 0.0;
        }
        // One provisional line at a time, and only while the decoder has nothing to save.
        let room = pace.room(previewed.elapsed());
        for job in tracks.cut([me.source.is_none(), them.source.is_none()], room) {
            if job.looks() {
                previewed = Instant::now();
            }
            queue(job);
        }
        let ms = recorded.as_millis() as u64;
        state.update_live(|l| {
            l.elapsed_ms = ms;
            l.me = tracks.me.level;
            l.them = tracks.them.level;
        });
        if saved.elapsed() >= Duration::from_secs(5) {
            saved = Instant::now();
            let _ = state.change(key, |p| {
                p.duration_ms = ms;
                Ok(())
            });
        }
    }
    // The last words go to the decoder before the sources close, which can take a moment.
    tracks.flush().into_iter().for_each(&queue);
    drop(send);
    drop((me, them));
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
    use std::{
        collections::VecDeque,
        sync::{Condvar, Mutex},
    };
    fn tone(seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize)
            .map(|i| 0.3 * ((i as f32) * 0.07).sin())
            .collect()
    }
    fn silence(seconds: f32) -> Vec<f32> {
        vec![0.0; (seconds * RATE as f32) as usize]
    }
    /// Words with the short gaps of speech between them. A steady tone that long reads as a hum.
    fn talk(seconds: usize) -> Vec<f32> {
        [tone(0.4), silence(0.1)].concat().repeat(seconds * 2)
    }
    fn at(who: Who, second: usize, text: &str) -> Line {
        Line {
            who,
            start: second * RATE,
            end: (second + 6) * RATE,
            text: text.into(),
        }
    }
    /// The decoder is idle, keeping up, and knows the language.
    const FREE: Room = Room {
        look: true,
        follow: true,
        sure: true,
    };
    /// It is behind on the chunks it must save.
    const BUSY: Room = Room {
        look: false,
        follow: false,
        sure: true,
    };
    fn shown(board: &Board) -> Vec<(&'static str, String, String, bool)> {
        board
            .live()
            .into_iter()
            .map(|l| (l.who, l.time, l.text, l.soft))
            .collect()
    }
    #[test]
    fn a_provisional_line_waits_for_new_speech() {
        let mut track = Track::new(Who::Me);
        track.pcm = [silence(0.2), tone(0.3)].concat();
        assert!(track.preview(true).is_none(), "too little audio to look at");
        track.pcm.extend(tone(0.5));
        let chunk = track.preview(true).expect("a second with speech in it");
        assert_eq!(
            (chunk.who, chunk.start, chunk.pcm.len()),
            (Who::Me, 0, RATE)
        );
        assert!(
            track.preview(true).is_none(),
            "nothing new since the last look"
        );
        track.pcm.extend(silence(3.0));
        assert!(
            track.preview(true).is_none(),
            "silence adds nothing to look at"
        );
        track.pcm.extend(tone(1.0));
        let chunk = track.preview(true).expect("more speech");
        assert_eq!(
            (chunk.start, chunk.pcm.len()),
            (0, RATE * 5),
            "the whole stretch, from where it began"
        );
        track.pcm = silence(2.0);
        track.previewed = 0;
        assert!(
            track.preview(true).is_none(),
            "a quiet room is never decoded"
        );
    }
    #[test]
    fn the_first_words_wait_for_enough_audio_to_tell_their_language() {
        let unsure = Room {
            sure: false,
            ..FREE
        };
        let mut tracks = Tracks::new();
        tracks.them.pcm = [silence(0.2), tone(0.8)].concat();
        tracks.me.pcm = silence(1.0);
        assert!(tracks.cut([false, false], unsure).is_empty());
        assert_eq!(
            (tracks.them.previewed, tracks.them.shown),
            (0, false),
            "the wait uses nothing up"
        );
        // A greeting followed by silence is as much as there will be. It is looked at as it is.
        tracks.them.pcm.extend(silence(1.0));
        tracks.me.pcm.extend(silence(1.0));
        let jobs = tracks.cut([false, false], unsure);
        assert!(
            matches!(&jobs[..], [Job::Preview(chunk)] if chunk.who == Who::Them && chunk.pcm.len() == RATE * 2)
        );
        // The microphone waits behind a call that is waiting, as behind one that is mid-word.
        let mut tracks = Tracks::new();
        tracks.me.pcm = [silence(0.2), tone(2.0)].concat();
        tracks.them.pcm = [silence(0.4), tone(0.8)].concat();
        assert!(tracks.cut([false, false], unsure).is_empty());
        assert_eq!((tracks.me.previewed, tracks.me.shown), (0, false));
        // Once a language is known a second of speech is enough again.
        let jobs = tracks.cut([false, false], FREE);
        assert!(matches!(&jobs[..], [Job::Preview(chunk)] if chunk.who == Who::Them));
    }
    #[test]
    fn a_chunk_cut_mid_speech_brings_a_look_at_what_follows() {
        // Eight seconds, a pause that ends the chunk, and two more seconds already on screen.
        let said = [talk(8), silence(0.6), talk(2)].concat();
        let mut tracks = Tracks::new();
        tracks.them.pcm = said.clone();
        let jobs = tracks.cut([false, false], FREE);
        let [Job::Final(chunk, Some(rest))] = &jobs[..] else {
            panic!("one chunk with a look at the rest");
        };
        assert!(chunk.pcm.len() > RATE * 79 / 10 && chunk.pcm.len() < RATE * 86 / 10);
        assert_eq!(
            (rest.who, rest.start, chunk.pcm.len() + rest.pcm.len()),
            (Who::Them, chunk.pcm.len(), said.len()),
            "the rest starts where the chunk ends"
        );
        assert!(jobs[0].looks(), "it counts as the look of this moment");
        assert_eq!(
            (tracks.them.previewed, tracks.them.shown),
            (rest.pcm.len(), true)
        );
        // A decoder that is behind is given the chunk alone.
        let mut tracks = Tracks::new();
        tracks.them.pcm = said.clone();
        let jobs = tracks.cut([false, false], BUSY);
        assert!(matches!(&jobs[..], [Job::Final(_, None)]));
        assert!(!jobs[0].looks());
        // A chunk that ends at a pause leaves nothing worth a look.
        let mut tracks = Tracks::new();
        tracks.them.pcm = [talk(8), silence(0.6)].concat();
        assert!(matches!(
            &tracks.cut([false, false], FREE)[..],
            [Job::Final(_, None)]
        ));
        // The microphone's rest waits while the call has something new, as its looks do.
        let mut tracks = Tracks::new();
        tracks.me.pcm = said;
        tracks.them.pcm = [silence(10.0), tone(0.6)].concat();
        let jobs = tracks.cut([false, false], FREE);
        assert!(matches!(&jobs[..], [Job::Final(chunk, None)] if chunk.who == Who::Me));
    }
    #[test]
    fn a_word_or_two_does_not_set_a_speakers_language() {
        // A chunk is at least six seconds long, however little was said in it.
        let reply = [silence(3.0), tone(0.5), silence(4.0)].concat();
        assert!(reply.len() >= SURE * 3 && !tells_language(&reply));
        let sentence = [
            silence(1.0),
            tone(1.4),
            silence(0.3),
            tone(1.2),
            silence(3.0),
        ]
        .concat();
        assert!(tells_language(&sentence));
    }
    #[test]
    fn a_cut_starts_the_next_provisional_line_and_takes_back_one_that_was_noise() {
        let mut track = Track::new(Who::Them);
        track.pcm = [silence(0.2), tone(0.8)].concat();
        assert!(track.preview(true).is_some());
        // The chunk that covers a provisional line is saved in its place, from the same start.
        assert!(matches!(track.take(true), Some(Job::Final(chunk, None)) if chunk.start == 0));
        assert_eq!(
            (track.start, track.previewed, track.shown),
            (RATE, 0, false)
        );
        // A silent stretch that showed nothing is skipped without a word to the decoder.
        track.pcm = silence(1.0);
        assert!(track.take(true).is_none());
        // A steady hum can drown what first looked like speech. Its line is taken back.
        track.pcm = [silence(0.2), tone(0.6)].concat();
        assert!(track.preview(true).is_some());
        track.pcm.extend(tone(10.0));
        assert!(matches!(track.take(true), Some(Job::Clear(Who::Them))));
        assert!(track.take(true).is_none(), "nothing is left to cut");
    }
    #[test]
    fn the_call_is_looked_at_before_the_microphone() {
        let who = |jobs: &[Job]| match jobs {
            [Job::Preview(chunk)] => Some(chunk.who),
            [] => None,
            _ => panic!("one look at a time"),
        };
        let mut tracks = Tracks::new();
        let said = [silence(0.2), tone(0.8)].concat();
        tracks.me.pcm = said.clone();
        tracks.them.pcm = said;
        assert!(
            tracks.cut([false, false], BUSY).is_empty(),
            "the decoder is busy"
        );
        assert_eq!(who(&tracks.cut([false, false], FREE)), Some(Who::Them));
        // The call has nothing new, so the microphone can be told from it.
        assert_eq!(who(&tracks.cut([false, false], FREE)), Some(Who::Me));
        assert_eq!(who(&tracks.cut([false, false], FREE)), None);
        // While the call is mid-word the microphone waits, even with more to show.
        tracks.me.pcm.extend([silence(0.2), tone(0.8)].concat());
        tracks.them.pcm.extend(tone(0.4));
        assert_eq!(who(&tracks.cut([false, false], FREE)), None);
        tracks.them.pcm.extend(tone(0.4));
        assert_eq!(who(&tracks.cut([false, false], FREE)), Some(Who::Them));
        // A finished chunk leaves no room for a look, and the call's goes to the decoder first.
        let jobs = tracks.flush();
        assert!(
            matches!(&jobs[..], [Job::Final(first, None), Job::Final(second, None)]
                if first.who == Who::Them && second.who == Who::Me)
        );
        // A source that has stopped is decoded as it stands.
        tracks.me.pcm = [silence(0.2), tone(0.8)].concat();
        assert!(tracks.cut([false, false], BUSY).is_empty());
        assert!(
            matches!(&tracks.cut([true, false], BUSY)[..], [Job::Final(chunk, None)] if chunk.who == Who::Me)
        );
    }
    #[test]
    fn the_live_view_gets_the_newest_saved_lines_then_what_is_being_said() {
        let mut board = Board::default();
        // Chunks finish out of spoken order when two people talk at once.
        for (second, text) in [(10, "Two."), (0, "One."), (30, "Four."), (20, "Three.")] {
            board.settle(Who::Them, Some(at(Who::Them, second, text)));
        }
        board.soft[slot(Who::Me)] = Some(at(Who::Me, 41, "I think we should"));
        assert_eq!(
            shown(&board),
            [
                ("Them", "00:10".into(), "Two.".into(), false),
                ("Them", "00:20".into(), "Three.".into(), false),
                ("Them", "00:30".into(), "Four.".into(), false),
                ("Me", "00:41".into(), "I think we should".into(), true),
            ]
        );
        // The chunk that covers a provisional line takes its place.
        board.settle(Who::Me, Some(at(Who::Me, 41, "I think we should wait.")));
        assert_eq!(
            shown(&board).last(),
            Some(&(
                "Me",
                "00:41".into(),
                "I think we should wait.".into(),
                false
            ))
        );
        // So does one with no words in it.
        board.soft[slot(Who::Me)] = Some(at(Who::Me, 50, "Thank"));
        board.settle(Who::Me, None);
        assert!(shown(&board).iter().all(|line| !line.3));
        assert_eq!(board.lines.len(), 5);
    }
    #[test]
    fn lines_that_read_alike_in_the_transcript_are_numbered() {
        let short = |who, start: usize, text: &str| Line {
            who,
            start,
            end: start + RATE / 2,
            text: text.into(),
        };
        let nth = |board: &Board| -> Vec<(&'static str, String, bool, usize)> {
            board
                .live()
                .into_iter()
                .map(|l| (l.who, l.time, l.soft, l.nth))
                .collect()
        };
        let mut board = Board::default();
        board.settle(Who::Them, Some(at(Who::Them, 65, "Go on.")));
        // Notes were paused half a second into a sentence, and it went on in the same second.
        board.settle(Who::Me, Some(short(Who::Me, 65 * RATE + RATE / 5, "So.")));
        board.soft[slot(Who::Me)] = Some(short(Who::Me, 65 * RATE + RATE * 7 / 10, "The next"));
        assert_eq!(
            nth(&board),
            [
                // The other speaker's line at that second is a different line.
                ("Them", "01:05".into(), false, 0),
                ("Me", "01:05".into(), false, 0),
                ("Me", "01:05".into(), true, 1),
            ]
        );
        // Saved, it is still the second line that reads `[01:05] Me`.
        board.settle(
            Who::Me,
            Some(short(Who::Me, 65 * RATE + RATE * 7 / 10, "The next thing.")),
        );
        assert_eq!(nth(&board).last(), Some(&("Me", "01:05".into(), false, 1)));
        // A second later it is the only one.
        board.soft[slot(Who::Me)] = Some(short(Who::Me, 66 * RATE + RATE / 2, "And"));
        assert_eq!(nth(&board).last(), Some(&("Me", "01:06".into(), true, 0)));
    }
    #[test]
    fn a_provisional_microphone_line_that_repeats_the_call_is_not_shown() {
        let mut board = Board::default();
        board.settle(
            Who::Them,
            Some(at(
                Who::Them,
                0,
                "Can everyone see the quarterly roadmap slide?",
            )),
        );
        board.soft[slot(Who::Me)] = Some(at(Who::Me, 1, "can everyone see the quarterly roadmap"));
        assert!(shown(&board).iter().all(|line| !line.3));
        // The other side may still be mid-sentence.
        let mut board = Board::default();
        board.soft[slot(Who::Them)] = Some(at(Who::Them, 0, "We should ship the beta on Friday"));
        board.soft[slot(Who::Me)] = Some(at(Who::Me, 1, "we should ship the beta on friday"));
        assert_eq!(
            shown(&board),
            [(
                "Them",
                "00:00".into(),
                "We should ship the beta on Friday".into(),
                true
            )]
        );
        // A word or two of theirs is echo too, until the saved line says otherwise.
        board.soft[slot(Who::Me)] = Some(at(Who::Me, 1, "Friday."));
        assert_eq!(shown(&board).len(), 1);
        // What the user says themselves stays.
        board.soft[slot(Who::Me)] = Some(at(Who::Me, 1, "Sounds good, let's do that then"));
        assert_eq!(shown(&board).len(), 2);
        // The microphone's chunk can finish first. It is not saved just to be removed again.
        board.settle(
            Who::Me,
            Some(at(Who::Me, 1, "we should ship the beta on friday")),
        );
        assert!(board.lines.is_empty());
        board.settle(
            Who::Me,
            Some(at(Who::Me, 1, "Sounds good to me, let's do that.")),
        );
        assert_eq!(board.lines.len(), 1);
    }
    #[test]
    fn provisional_lines_expect_the_language_last_heard() {
        let mut board = Board::default();
        assert_eq!(board.language(Who::Me), None);
        board.heard[slot(Who::Them)] = Some("es");
        assert_eq!(board.language(Who::Me), Some("es"));
        board.heard[slot(Who::Me)] = Some("en");
        assert_eq!(
            (board.language(Who::Me), board.language(Who::Them)),
            (Some("en"), Some("es"))
        );
    }
    #[test]
    fn a_slow_decoder_is_asked_for_fewer_provisional_lines() {
        let pace = Pace::default();
        assert_eq!(pace.gap(), PREVIEW_EVERY);
        pace.took_ms.store(100, Ordering::Release);
        assert_eq!(pace.gap(), PREVIEW_EVERY);
        pace.took_ms.store(900, Ordering::Release);
        assert_eq!(pace.gap(), Duration::from_millis(2700));
        let room = |since: u64| {
            let room = pace.room(Duration::from_millis(since));
            (room.look, room.follow, room.sure)
        };
        assert_eq!(room(2600), (false, true, false));
        assert_eq!(room(2700), (true, true, false));
        // A job in hand rules out another look. Two mean it is behind.
        pace.sure.store(true, Ordering::Release);
        pace.waiting.store(1, Ordering::Release);
        assert_eq!(room(9000), (false, true, true));
        pace.waiting.store(2, Ordering::Release);
        assert_eq!(room(9000), (false, false, true));
    }
    /// Replays a recording as a call that the microphone overhears from the speakers, and prints
    /// what the live view shows as it goes. Run with `--ignored --nocapture`. `VYRRA_TEST_MODEL`
    /// picks a model other than the default.
    #[test]
    #[ignore = "requires VYRRA_TEST_MODELS_DIR and VYRRA_TEST_WAV"]
    fn live_lines_follow_a_recording() {
        use crate::dictation::{audio::read_wav, catalog::DEFAULT_ID};
        let var = |name: &str| std::env::var(name);
        let folder = std::path::PathBuf::from(var("VYRRA_TEST_MODELS_DIR").unwrap());
        let id = var("VYRRA_TEST_MODEL").unwrap_or_else(|_| DEFAULT_ID.into());
        let decoder = MeetingDecoder::open(&id, &folder).unwrap();
        let call = read_wav(std::path::Path::new(&var("VYRRA_TEST_WAV").unwrap())).unwrap();
        let (pace, mut board, mut tracks) = (Pace::default(), Board::default(), Tracks::new());
        // Recorded time of the last provisional look, and of the first line of each kind.
        let (mut looked, mut first_soft, mut first_saved) = (Duration::ZERO, None, None);
        let (mut looks, mut slowest, mut echoes) = (0, 0, 0);
        let mut run = |jobs: Vec<Job>, at: Duration, board: &mut Board| {
            for job in jobs {
                let kind = match &job {
                    Job::Final(_, None) => "saved",
                    Job::Final(_, Some(_)) => "both",
                    Job::Preview(_) => "look",
                    Job::Clear(_) => "clear",
                };
                let saved = board.apply(job, &decoder, &pace).unwrap();
                let took = pace.took_ms.load(Ordering::Acquire);
                looks += usize::from(kind != "saved" && kind != "clear");
                slowest = slowest.max(took);
                let view = board.live();
                echoes += usize::from(view.iter().any(|l| l.who == "Me"));
                if saved {
                    first_saved.get_or_insert(at);
                }
                if view.iter().any(|l| l.soft) {
                    first_soft.get_or_insert(at);
                }
                let tail: Vec<String> = view
                    .iter()
                    .rev()
                    .take(2)
                    .rev()
                    .map(|l| {
                        let mark = if l.soft { "~" } else { " " };
                        format!("{mark}[{}] {}: {}", l.time, l.who, l.text)
                    })
                    .collect();
                println!(
                    "{:>5.1}s {kind:<5} {took:>4} ms  {}",
                    at.as_secs_f32(),
                    tail.join("  |  ")
                );
            }
        };
        for (i, heard) in call.chunks(RATE / 5).enumerate() {
            let at = Duration::from_millis(200 * (i as u64 + 1));
            tracks.them.push(heard, at);
            let overheard: Vec<f32> = heard.iter().map(|s| s * 0.3).collect();
            tracks.me.push(&overheard, at);
            let room = Room {
                look: at - looked >= pace.gap(),
                follow: true,
                sure: board.sure(&decoder),
            };
            let jobs = tracks.cut([false, false], room);
            if jobs.iter().any(Job::looks) {
                looked = at;
            }
            run(jobs, at, &mut board);
        }
        let end = Duration::from_secs_f64(call.len() as f64 / RATE as f64);
        run(tracks.flush(), end, &mut board);
        let transcript = transcript::render(&board.lines);
        println!(
            "{transcript}\n{looks} looks, slowest decode {slowest} ms, echo shown {echoes} times"
        );
        assert_eq!(
            echoes, 0,
            "the overheard call never shows as the user's words"
        );
        assert!(first_soft.expect("a provisional line") < first_saved.expect("a saved line"));
        assert!(
            board.live().iter().all(|l| !l.soft),
            "nothing is left unsaved"
        );
        assert!(
            board.lines.iter().all(|l| l.who == Who::Them),
            "the echo is gone"
        );
        let words = transcript.to_lowercase();
        assert!(
            ["blue", "notebook", "friday"]
                .iter()
                .all(|w| words.contains(w))
        );
    }
    /// A source for tests. It gives one sample a tick until its desk hushes or stops it.
    struct Fake(Desk);
    impl Sound for Fake {
        fn drain(&self) -> Result<Vec<f32>> {
            match *self.0.stopped.lock().unwrap() {
                Some(reason) => Err(reason),
                None if self.0.hushed.load(Ordering::Acquire) => Ok(Vec::new()),
                None => Ok(vec![0.5]),
            }
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            self.0.closed.fetch_add(1, Ordering::AcqRel);
        }
    }
    /// Opens fake sources, and plays the system they are opened on.
    #[derive(Clone, Default)]
    struct Desk {
        /// Why the source that is open has stopped.
        stopped: Arc<Mutex<Option<&'static str>>>,
        /// While set, a source gives nothing and reports nothing.
        hushed: Arc<AtomicBool>,
        /// What the next attempts to open a source are told, first one first. With nothing left
        /// they open one.
        answers: Arc<Mutex<VecDeque<&'static str>>>,
        attempts: Arc<AtomicUsize>,
        closed: Arc<AtomicUsize>,
        /// While set, an attempt gets no answer.
        hung: Arc<(Mutex<bool>, Condvar)>,
    }
    impl Desk {
        fn open(&self) -> Result<Fake> {
            self.attempts.fetch_add(1, Ordering::AcqRel);
            let (hung, freed) = &*self.hung;
            drop(
                freed
                    .wait_while(hung.lock().unwrap(), |hung| *hung)
                    .unwrap(),
            );
            if let Some(answer) = self.answers.lock().unwrap().pop_front() {
                return Err(answer);
            }
            *self.stopped.lock().unwrap() = None;
            Ok(Fake(self.clone()))
        }
        fn opener(&self) -> impl Fn() -> Result<Fake> + Send + Sync + 'static {
            let desk = self.clone();
            move || desk.open()
        }
        fn stop(&self, reason: &'static str) {
            *self.stopped.lock().unwrap() = Some(reason);
        }
        fn hush(&self, hushed: bool) {
            self.hushed.store(hushed, Ordering::Release);
        }
        fn hang(&self, hung: bool) {
            *self.hung.0.lock().unwrap() = hung;
            self.hung.1.notify_all();
        }
        fn attempts(&self) -> usize {
            self.attempts.load(Ordering::Acquire)
        }
        /// Waits for the attempts begun so far to number `count`. They begin on their own threads.
        fn attempted(&self, count: usize) {
            until("attempts begun", || self.attempts() == count);
        }
        /// Waits for the sources closed so far to number `count`. They are closed on other threads.
        fn closed(&self, count: usize) {
            until("sources closed", || {
                self.closed.load(Ordering::Acquire) == count
            });
        }
    }
    /// Waits for something another thread does.
    fn until(what: &str, done: impl Fn() -> bool) {
        for _ in 0..4000 {
            if done() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("waited four seconds for: {what}");
    }
    /// Ticks at `now` until the attempt in progress, if there is one, has answered. Attempts run
    /// on their own threads.
    fn settle(side: &mut Side<Fake>, now: Instant) -> Turn {
        for _ in 0..4000 {
            let (_, turn) = side.tick(now);
            if turn != Turn::Same || side.again.attempt.is_none() {
                return turn;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the attempt never answered");
    }
    const SECOND: Duration = Duration::from_secs(1);
    const TENTH: Duration = Duration::from_millis(100);

    #[test]
    fn a_source_that_stops_is_opened_again() {
        // What happened to the call's audio when macOS restarted its capture service a few minutes
        // into a call: the capture ended, and the rest of the note held one side.
        let desk = Desk::default();
        let begun = Instant::now();
        let mut side = Side::new(desk.open(), desk.opener(), |_| true, begun);
        assert_eq!(side.tick(begun), (vec![0.5], Turn::Same));
        let start = begun + SECOND * 240;
        desk.stop("It stopped.");
        assert_eq!(side.tick(start), (vec![], Turn::Lost));
        assert_eq!(side.missing, Some("It stopped."));
        assert!(side.source.is_none());
        desk.closed(1);
        // It is given a second, then opened again.
        assert_eq!(settle(&mut side, start + SECOND - TENTH), Turn::Same);
        assert_eq!(desk.attempts(), 1);
        assert_eq!(settle(&mut side, start + SECOND), Turn::Back);
        assert_eq!((desk.attempts(), side.missing), (2, None));
        assert_eq!(side.tick(start + SECOND + TENTH), (vec![0.5], Turn::Same));
        // And again the next time, as soon as the first time.
        desk.stop("It stopped.");
        assert_eq!(side.tick(start + SECOND * 60), (vec![], Turn::Lost));
        assert_eq!(settle(&mut side, start + SECOND * 61 - TENTH), Turn::Same);
        assert_eq!(settle(&mut side, start + SECOND * 61), Turn::Back);
        desk.closed(2);
    }
    #[test]
    fn a_source_that_keeps_stopping_is_opened_less_often() {
        let desk = Desk::default();
        let begun = Instant::now();
        let mut side = Side::new(desk.open(), desk.opener(), |_| true, begun);
        let mut now = begun + STEADY;
        desk.stop("It stopped.");
        assert_eq!(side.tick(now), (vec![], Turn::Lost));
        now += SECOND;
        assert_eq!(settle(&mut side, now), Turn::Back);
        // It opens, and stops again at once. A capture that will not stay open is not opened and
        // closed every second for the rest of the note.
        for wait in [2, 4, 8, 8] {
            desk.stop("It stopped.");
            assert_eq!(side.tick(now + TENTH), (vec![], Turn::Lost));
            now += TENTH + SECOND * wait;
            assert_eq!(settle(&mut side, now - TENTH), Turn::Same, "{wait} s");
            assert_eq!(settle(&mut side, now), Turn::Back, "{wait} s");
        }
        // Once it has stayed open, the next stop is answered in a second again.
        now += STEADY;
        assert_eq!(side.tick(now), (vec![0.5], Turn::Same));
        desk.stop("It stopped.");
        assert_eq!(side.tick(now), (vec![], Turn::Lost));
        assert_eq!(settle(&mut side, now + SECOND - TENTH), Turn::Same);
        assert_eq!(settle(&mut side, now + SECOND), Turn::Back);
        // Notes that began a moment ago count as not settled yet.
        let desk = Desk::default();
        let mut side = Side::new(desk.open(), desk.opener(), |_| true, begun);
        desk.stop("It stopped.");
        assert_eq!(side.tick(begun + SECOND), (vec![], Turn::Lost));
        assert_eq!(settle(&mut side, begun + SECOND * 3 - TENTH), Turn::Same);
        assert_eq!(settle(&mut side, begun + SECOND * 3), Turn::Back);
    }
    #[test]
    fn attempts_that_fail_come_further_apart() {
        let desk = Desk::default();
        desk.answers.lock().unwrap().extend(["Away."; 3]);
        let start = Instant::now();
        // Notes that began without the source look for it too.
        let mut side = Side::new(Err("Away."), desk.opener(), |_| true, start);
        for (second, opens) in [(1, false), (3, false), (7, false), (15, true)] {
            let before = desk.attempts();
            assert_eq!(
                settle(&mut side, start + SECOND * second - TENTH),
                Turn::Same
            );
            assert_eq!(desk.attempts(), before, "early, before second {second}");
            let turn = settle(&mut side, start + SECOND * second);
            assert_eq!(desk.attempts(), before + 1, "late, at second {second}");
            assert_eq!(turn, if opens { Turn::Back } else { Turn::Same });
            assert_eq!(side.missing.is_none(), opens);
        }
        assert_eq!(patience(40), SECOND * 8);
    }
    #[test]
    fn a_final_answer_is_not_asked_for_again() {
        let returns: fn(&str) -> bool = |error| !["Refused.", "Turned off."].contains(&error);
        let begun = Instant::now();
        let start = begun + STEADY;
        // The source stops, and the attempts to open it again are refused. The first refusal is
        // asked about once more. The second stands, and is what the note then says, since it
        // names the way out.
        let desk = Desk::default();
        let mut side = Side::new(desk.open(), desk.opener(), returns, begun);
        desk.stop("It stopped.");
        assert_eq!(side.tick(start), (vec![], Turn::Lost));
        desk.answers.lock().unwrap().extend(["Refused."; 2]);
        assert_eq!(settle(&mut side, start + SECOND), Turn::Same);
        assert_eq!((desk.attempts(), side.missing), (2, Some("It stopped.")));
        assert_eq!(settle(&mut side, start + SECOND * 3), Turn::Lost);
        assert_eq!((desk.attempts(), side.missing), (3, Some("Refused.")));
        assert_eq!(settle(&mut side, start + SECOND * 3600), Turn::Same);
        assert_eq!(desk.attempts(), 3);
        // A refusal that is not repeated was not the last word: after another answer, or none,
        // the next refusal is asked about again.
        let desk = Desk::default();
        let mut side = Side::new(desk.open(), desk.opener(), returns, begun);
        desk.stop("It stopped.");
        assert_eq!(side.tick(start), (vec![], Turn::Lost));
        desk.answers
            .lock()
            .unwrap()
            .extend(["Refused.", "Away.", "Refused."]);
        for second in [1, 3, 7] {
            assert_eq!(settle(&mut side, start + SECOND * second), Turn::Same);
        }
        assert_eq!(settle(&mut side, start + SECOND * 15), Turn::Back);
        assert_eq!((desk.attempts(), side.missing), (5, None));
        // A source the user turned off stays off.
        let desk = Desk::default();
        let mut side = Side::new(desk.open(), desk.opener(), returns, start);
        desk.stop("Turned off.");
        assert_eq!(side.tick(start), (vec![], Turn::Lost));
        assert_eq!(settle(&mut side, start + SECOND * 3600), Turn::Same);
        assert_eq!((desk.attempts(), side.missing), (1, Some("Turned off.")));
        // And notes that began with a refusal do not ask again.
        let desk = Desk::default();
        let mut side = Side::new(Err("Refused."), desk.opener(), returns, start);
        assert_eq!(settle(&mut side, start + SECOND * 3600), Turn::Same);
        assert_eq!((desk.attempts(), side.missing), (0, Some("Refused.")));
    }
    #[test]
    fn an_attempt_that_hangs_is_left_behind() {
        let desk = Desk::default();
        let start = Instant::now();
        let mut side = Side::new(Err("Away."), desk.opener(), |_| true, start);
        desk.hang(true);
        let began = start + SECOND;
        assert_eq!(side.tick(began), (vec![], Turn::Same));
        assert!(side.again.attempt.is_some());
        // The loop is not held up meanwhile, and nothing else is tried.
        assert_eq!(
            side.tick(began + ATTEMPT_LIMIT - TENTH),
            (vec![], Turn::Same)
        );
        assert!(side.again.attempt.is_some());
        assert_eq!(side.tick(began + ATTEMPT_LIMIT), (vec![], Turn::Same));
        assert!(side.again.attempt.is_none());
        assert_eq!(side.missing, Some("Away."));
        desk.attempted(1);
        // The next attempt opens the source. What the first one opens after all is closed.
        desk.hang(false);
        desk.closed(1);
        let next = began + ATTEMPT_LIMIT + patience(1);
        assert_eq!(settle(&mut side, next - TENTH), Turn::Same);
        assert_eq!(settle(&mut side, next), Turn::Back);
        assert_eq!(desk.attempts(), 2);
        drop(side);
        desk.closed(2);
    }
    #[test]
    fn attempts_that_hang_do_not_pile_up() {
        let desk = Desk::default();
        let start = Instant::now();
        let mut side = Side::new(Err("Away."), desk.opener(), |_| true, start);
        desk.hang(true);
        let (mut now, mut began) = (start, start);
        for count in 1..=ATTEMPTS_AT_ONCE {
            now += patience(count as u32 - 1);
            began = now;
            assert_eq!(side.tick(now), (vec![], Turn::Same));
            assert!(side.again.attempt.is_some(), "attempt {count} begins");
            desk.attempted(count);
            now += ATTEMPT_LIMIT;
            assert_eq!(side.tick(now), (vec![], Turn::Same));
            assert!(side.again.attempt.is_none(), "attempt {count} is left");
        }
        // The system answers none of them, and one more would only wait with them.
        now += SECOND * 60;
        assert_eq!(side.tick(now), (vec![], Turn::Same));
        assert!(side.again.attempt.is_none());
        assert_eq!(desk.attempts(), ATTEMPTS_AT_ONCE);
        // One more is made every five minutes all the same. A service that has come back may
        // answer a new attempt though it never answers the old ones.
        now = began + RETRY_STUCK;
        assert_eq!(side.tick(now - TENTH), (vec![], Turn::Same));
        assert!(side.again.attempt.is_none());
        assert_eq!(side.tick(now), (vec![], Turn::Same));
        assert!(side.again.attempt.is_some());
        desk.attempted(ATTEMPTS_AT_ONCE + 1);
        now += ATTEMPT_LIMIT;
        assert_eq!(side.tick(now), (vec![], Turn::Same));
        now += SECOND * 60;
        assert_eq!(side.tick(now), (vec![], Turn::Same));
        assert!(side.again.attempt.is_none());
        // Once it answers, each closes what it opened and the next attempt is made.
        desk.hang(false);
        desk.closed(ATTEMPTS_AT_ONCE + 1);
        until("the attempts to end", || {
            Arc::strong_count(&side.again.running) == 1
        });
        assert_eq!(settle(&mut side, now), Turn::Back);
        assert_eq!(desk.attempts(), ATTEMPTS_AT_ONCE + 2);
        assert_eq!(side.tick(now + TENTH), (vec![0.5], Turn::Same));
    }
    #[test]
    fn a_microphone_that_goes_silent_is_opened_again() {
        // On macOS the default microphone reports nothing when it is unplugged or its headset
        // switches off. It stops delivering, and the notes went on without that side.
        let desk = Desk::default();
        let begun = Instant::now();
        let mut side = Side::new(desk.open(), desk.opener(), |_| true, begun).stalls_after(STALL);
        let mut now = begun + STEADY;
        assert_eq!(side.tick(now), (vec![0.5], Turn::Same));
        desk.hush(true);
        assert_eq!(side.tick(now + STALL - TENTH), (vec![], Turn::Same));
        now += STALL;
        assert_eq!(side.tick(now), (vec![], Turn::Lost));
        assert_eq!(side.missing, Some(STALLED));
        desk.closed(1);
        // It is opened again like a source that said it stopped, on the microphone there is now.
        desk.hush(false);
        assert_eq!(settle(&mut side, now + SECOND - TENTH), Turn::Same);
        now += SECOND;
        assert_eq!(settle(&mut side, now), Turn::Back);
        assert_eq!(side.tick(now + TENTH), (vec![0.5], Turn::Same));
    }
    #[test]
    fn silence_counts_only_against_a_source_that_was_heard_and_is_running() {
        let begun = Instant::now();
        // A microphone that has given nothing yet may still be starting. A headset takes seconds.
        let desk = Desk::default();
        desk.hush(true);
        let mut side = Side::new(desk.open(), desk.opener(), |_| true, begun).stalls_after(STALL);
        let mut now = begun + STALL * 20;
        assert_eq!(side.tick(now), (vec![], Turn::Same));
        // Paused notes pause the microphone. Its silence counts again once it is heard after
        // the pause, however long it takes to start.
        desk.hush(false);
        assert_eq!(side.tick(now), (vec![0.5], Turn::Same));
        desk.hush(true);
        for _ in 0..50 {
            now += SECOND;
            side.rest();
            assert_eq!(side.tick(now), (vec![], Turn::Same));
        }
        now += STALL * 20;
        assert_eq!(side.tick(now), (vec![], Turn::Same));
        desk.hush(false);
        assert_eq!(side.tick(now), (vec![0.5], Turn::Same));
        desk.hush(true);
        assert_eq!(side.tick(now + STALL - TENTH), (vec![], Turn::Same));
        now += STALL;
        assert_eq!(side.tick(now), (vec![], Turn::Lost));
        // The one opened in its place has not been heard yet either.
        now += SECOND;
        assert_eq!(settle(&mut side, now), Turn::Back);
        assert_eq!(side.tick(now + STALL * 20), (vec![], Turn::Same));
        // The call's audio is quiet whenever nobody speaks. It is never judged by its silence.
        let desk = Desk::default();
        let mut side = Side::new(desk.open(), desk.opener(), |_| true, begun);
        assert_eq!(side.tick(begun), (vec![0.5], Turn::Same));
        desk.hush(true);
        assert_eq!(side.tick(begun + STALL * 100), (vec![], Turn::Same));
    }
    #[test]
    fn a_source_that_comes_back_keeps_time_without_carrying_the_silence() {
        let mut track = Track::new(Who::Them);
        track.push(&talk(3), SECOND * 3);
        // The source has stopped. What it left is decoded as it is.
        let Some(Job::Final(before, None)) = track.take(true) else {
            panic!("the words before the gap");
        };
        assert_eq!(before.start, 0);
        // Forty minutes later it is back.
        let back = SECOND * 40 * 60;
        track.skip_to(back);
        track.push(&talk(3), back + SECOND * 3);
        assert_eq!(track.pcm.len(), 3 * RATE, "the gap is kept as silence");
        let Some(Job::Final(after, None)) = track.take(true) else {
            panic!("the words after the gap");
        };
        assert_eq!(after.start, 40 * 60 * RATE);
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn the_calls_audio_is_opened_again_unless_macos_or_the_user_said_no() {
        assert!(RemoteAudio::returns(AUDIO_INTERRUPTED));
        assert!(RemoteAudio::returns(UNANSWERED));
        assert!(!RemoteAudio::returns(AUDIO_ENDED));
        for source in [SYSTEM, "us.zoom.xos"] {
            assert!(RemoteAudio::returns(capture_warning(source, false)));
            assert!(!RemoteAudio::returns(capture_warning(source, true)));
        }
    }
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
        for text in [AUDIO_INTERRUPTED, AUDIO_ENDED] {
            assert!(!text.contains(setting) && !text.contains("Microphone"));
        }
    }
}
