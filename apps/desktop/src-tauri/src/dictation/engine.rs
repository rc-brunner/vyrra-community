use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, Once, TryLockError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use super::catalog::{SpeechModel, Stage};
const DAMAGED: &str =
    "The speech model failed its integrity check. Download it again or import the matching file.";
pub type Result<T> = std::result::Result<T, &'static str>;

/// Held by what runs whisper.cpp: loading a model, every decode from its first check to its
/// last line, and freeing a model that setup replaced or did not keep. Whisper frees its GPU
/// device as the process exits, and work on it then crashes the app on its way out. [`retire`]
/// takes this for good first. Left outside: reading a language's name, and freeing a model
/// that was removed by hand or that a note kept after it was replaced.
static WHISPER: Mutex<()> = Mutex::new(());
/// Set when the process is on its way out and whisper.cpp was still at work.
static LEAVING: AtomicBool = AtomicBool::new(false);
/// How long a decode that was told to stop gets to reach its next step.
const LAST_STEP: Duration = Duration::from_secs(2);

/// Waits its turn to run whisper.cpp. Nothing new starts once the process is leaving: whoever
/// asks then, or was already waiting here when the exit began, gives the turn back unused.
fn whisper() -> MutexGuard<'static, ()> {
    let turn = WHISPER.lock().unwrap_or_else(|e| e.into_inner());
    if LEAVING.load(Ordering::Acquire) {
        drop(turn);
        wait_out();
    }
    turn
}

/// Where work that the exit cut off waits for the process to end.
fn wait_out() -> ! {
    loop {
        std::thread::park();
    }
}

/// Whisper asks this between the steps of a decode. `true` stops it there.
unsafe extern "C" fn leaving(_: *mut std::ffi::c_void) -> bool {
    LEAVING.load(Ordering::Acquire)
}

/// Takes [`WHISPER`] for good if it comes free by `deadline`.
fn hold(deadline: Instant) -> bool {
    loop {
        match WHISPER.try_lock() {
            Ok(held) => std::mem::forget(held),
            Err(TryLockError::Poisoned(held)) => std::mem::forget(held.into_inner()),
            Err(TryLockError::WouldBlock) if Instant::now() >= deadline => return false,
            Err(TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
        }
        return true;
    }
}

/// Call first thing, before another thread exists or a model loads.
///
/// On macOS 15 and later whisper.cpp wires its GPU memory with Metal residency sets, and frees
/// its Metal device from a static destructor that asserts every set is gone. A model stays
/// loaded for as long as the app runs, so that assertion would abort the app each time it
/// quits. Without the sets the memory is paged like any other, as it is on macOS 14.
pub fn prepare() {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    // SAFETY: nothing else is running yet that could read or write the environment.
    unsafe {
        std::env::set_var("GGML_METAL_NO_RESIDENCY", "1");
    }
}

/// Keeps whisper.cpp unused from here on, for when the process is about to end. Work in
/// progress has until `deadline` to finish. After that the decode under way is stopped at its
/// next step, and whatever was waiting behind it never starts. If that step outlasts
/// [`LAST_STEP`] too, the process ends here, without the teardown such work can't survive
/// and without whatever the caller had left to do.
pub fn retire(deadline: Instant) {
    leave(deadline, LAST_STEP, 0);
}

/// [`retire`], with the wait for the last step, and the status of a process that has to end
/// on the spot, left to the caller. A test reaches that end with them and tells it apart.
pub(super) fn leave(deadline: Instant, last_step: Duration, status: i32) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if hold(deadline) {
            return;
        }
        LEAVING.store(true, Ordering::Release);
        if !hold(Instant::now() + last_step) {
            end_now(status);
        }
    });
}

/// Ends the process without running what the C and C++ runtimes keep for an exit. Whisper's
/// own teardown is among that, and it crashes under work that is still running.
fn end_now(status: i32) -> ! {
    unsafe extern "C" {
        fn _exit(status: std::ffi::c_int) -> !;
    }
    // SAFETY: `_exit` takes a number and does not come back.
    unsafe { _exit(status) }
}

/// Frees a model nothing uses any more, in its turn like the rest of whisper.cpp's work.
pub fn discard<T>(model: T) {
    let _turn = whisper();
    drop(model);
}

pub fn load_model(
    model: &SpeechModel,
    path: &Path,
    mut progress: impl FnMut(Stage, u64) -> Result<()>,
) -> Result<WhisperContext> {
    let mut file =
        File::open(path).map_err(|_| "Install the speech model on this device first.")?;
    if file.metadata().map_err(|_| DAMAGED)?.len() != model.bytes {
        return Err(DAMAGED);
    }
    let len =
        usize::try_from(model.bytes).map_err(|_| "Choose a smaller model for this device.")?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| "There is not enough memory. Choose a smaller speech model.")?;
    let mut hash = Sha256::new();
    let mut chunk = vec![0; 256 * 1024];
    loop {
        progress(Stage::Verifying, bytes.len() as u64)?;
        let count = file.read(&mut chunk).map_err(|_| DAMAGED)?;
        if count == 0 {
            break;
        }
        if count > len - bytes.len() {
            return Err(DAMAGED);
        }
        hash.update(&chunk[..count]);
        bytes.extend_from_slice(&chunk[..count]);
    }
    if bytes.len() != len || format!("{:x}", hash.finalize()) != model.sha256 {
        return Err(DAMAGED);
    }
    // Decode exactly the bytes checked above. Disable Whisper's default transcript logging.
    whisper_rs::install_logging_hooks();
    let mut options = WhisperContextParameters::default();
    // Metal is compiled in on Apple Silicon only. Whisper falls back to the CPU if it can't start.
    options.use_gpu(cfg!(all(target_os = "macos", target_arch = "aarch64")));
    let _turn = whisper();
    WhisperContext::new_from_buffer_with_params(&bytes, options)
        .map_err(|_| "The local speech engine could not load this model. Try a smaller model.")
}

pub fn install_model(
    model: &SpeechModel,
    path: &Path,
    offline: Option<&Path>,
    mut progress: impl FnMut(Stage, u64) -> Result<()>,
) -> Result<WhisperContext> {
    let parent = path.parent().ok_or("The model folder is unavailable.")?;
    fs::create_dir_all(parent).map_err(|_| "The model folder could not be opened.")?;
    let mut file = NamedTempFile::new_in(parent).map_err(|_| "There is no space for the model.")?;
    let mut source: Box<dyn Read> = if let Some(local) = offline {
        Box::new(File::open(local).map_err(|_| "The selected model could not be opened.")?)
    } else {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(1800)))
            .https_only(true)
            .build()
            .into();
        let response = agent
            .get(&model.url())
            .call()
            .map_err(|_| "The model download failed. Retry or import a local file.")?;
        Box::new(response.into_body().into_reader())
    };
    let mut chunk = vec![0; 256 * 1024];
    let mut received = 0;
    loop {
        progress(Stage::Transferring, received)?;
        let count = source
            .read(&mut chunk)
            .map_err(|_| "The model transfer was interrupted. Please retry.")?;
        if count == 0 {
            break;
        }
        received += count as u64;
        if received > model.bytes {
            return Err(DAMAGED);
        }
        file.write_all(&chunk[..count])
            .map_err(|_| "The model could not be saved. Check available disk space.")?;
    }
    if received != model.bytes {
        return Err(DAMAGED);
    }
    file.flush().map_err(|_| "The model could not be saved.")?;
    let context = load_model(model, file.path(), &mut progress)?;
    let installed = progress(Stage::Verifying, received).and_then(|()| {
        file.persist(path)
            .map_err(|_| "The verified model could not be installed.")
    });
    if let Err(error) = installed {
        // Setup was canceled while the model loaded, or its file could not be put in place.
        discard(context);
        return Err(error);
    }
    Ok(context)
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SpeechOptions {
    pub sound: super::feedback::Sound,
    pub panel_sounds: bool,
    pub language: Option<String>,
    pub translate_to_english: bool,
    pub vocabulary: Vec<String>,
    pub snippets: Vec<Snippet>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Snippet {
    pub phrase: String,
    pub text: String,
}

impl SpeechOptions {
    pub fn validate(&self) -> Result<()> {
        if let Some(lang) = &self.language
            && (lang.is_empty()
                || lang.len() > 12
                || !lang.bytes().all(|b| b.is_ascii_lowercase())
                || !whisper_rs::get_lang_id(lang).is_some_and(|id| (0..100).contains(&id)))
        {
            return Err("Choose a supported source language.");
        }
        if self.vocabulary.len() > 128
            || self.vocabulary.iter().any(|word| {
                word.contains('\0') || word.trim().is_empty() || word.chars().count() > 80
            })
            || self.snippets.len() > 256
            || self.snippets.iter().any(|s| {
                s.phrase.trim().is_empty()
                    || s.phrase.chars().count() > 160
                    || s.text.trim().is_empty()
                    || s.text.len() > 8192
            })
        {
            return Err("Check the length and contents of your dictionary or snippets.");
        }
        Ok(())
    }
}

fn spoken_phrase(s: &str) -> String {
    s.trim()
        .trim_end_matches(['.', '?', '!'])
        .trim_end()
        .to_lowercase()
}

pub fn transcribe(
    model: &WhisperContext,
    audio: &[f32],
    options: &SpeechOptions,
) -> Result<String> {
    decode(
        model,
        audio,
        options,
        SamplingStrategy::BeamSearch {
            beam_size: 5,
            patience: -1.0,
        },
    )
    .map(|(text, _)| text)
}

/// The text, and the language Whisper decoded it in: the one asked for, or the one it detected.
/// A caller can ask for that language on more of the same speech and skip the detection.
pub fn transcribe_heard(
    model: &WhisperContext,
    audio: &[f32],
    options: &SpeechOptions,
) -> Result<(String, Option<&'static str>)> {
    // Streaming meetings run in bounded slices. Keep their first words responsive.
    decode(
        model,
        audio,
        options,
        SamplingStrategy::Greedy { best_of: 1 },
    )
}

fn decode(
    model: &WhisperContext,
    audio: &[f32],
    options: &SpeechOptions,
    strategy: SamplingStrategy,
) -> Result<(String, Option<&'static str>)> {
    // Before anything else: the check below already reads a table whisper.cpp keeps.
    let turn = whisper();
    options.validate()?;
    // Silence and very short clicks otherwise cause Whisper to invent a closing phrase.
    if audio.len() < 3_200
        || !audio
            .chunks(320)
            .any(|frame| frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32 > 0.000004)
    {
        return Err("No speech was detected.");
    }
    let mut params = FullParams::new(strategy);
    params.set_n_threads(
        std::thread::available_parallelism().map_or(2, |v| v.get().clamp(1, 6)) as i32,
    );
    params.set_language(options.language.as_deref());
    params.set_translate(options.translate_to_english);
    params.set_no_context(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_suppress_blank(true);
    if !options.vocabulary.is_empty() {
        params.set_initial_prompt(&options.vocabulary.join(", "));
    }
    // SAFETY: the callback reads one static and is given no data.
    unsafe { params.set_abort_callback(Some(leaving)) };
    let mut state = model
        .create_state()
        .map_err(|_| "The device could not allocate memory for transcription.")?;
    // Whisper requires roughly a second of input, including for a single spoken word.
    let mut padded = Vec::new();
    let input = if audio.len() < 16_000 {
        padded.extend_from_slice(audio);
        padded.resize(16_000, 0.0);
        &padded[..]
    } else {
        audio
    };
    let done = state.full(params, input);
    if LEAVING.load(Ordering::Acquire) {
        // Stopped part way, or done too late to be saved. Half a result is handed to nobody,
        // and the state is left as it is: freeing it would use a GPU device that may be gone.
        std::mem::forget(state);
        drop(turn);
        wait_out();
    }
    done.map_err(|_| "Local transcription failed.")?;
    let mut text = String::new();
    for segment in state.as_iter() {
        if segment.no_speech_probability() < 0.8 {
            text.push_str(
                &segment
                    .to_str_lossy()
                    .map_err(|_| "A transcript segment could not be read.")?,
            );
        }
    }
    let text = text.trim();
    if text.is_empty() {
        return Err("No speech was detected.");
    }
    let language = whisper_rs::get_lang_str(state.full_lang_id_from_state());
    let phrase = spoken_phrase(text);
    let text = options
        .snippets
        .iter()
        .find(|s| spoken_phrase(&s.phrase) == phrase)
        .map_or_else(|| text.to_owned(), |s| s.text.clone());
    Ok((text, language))
}

/// Compare both production decode paths on the same labeled, local WAV files.
/// Inputs are opt-in test fixtures. Only aggregate edit counts and durations are printed.
#[cfg(test)]
#[test]
#[ignore = "requires VYRRA_TEST_MODEL and VYRRA_TEST_CORPUS (absolute WAV path, tab, reference per line)"]
fn paired_local_speech_accuracy() {
    use std::time::Instant;
    fn words(input: &str) -> Vec<String> {
        input
            .to_lowercase()
            .replace('’', "'")
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .map(|s| s.trim_matches('\''))
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    }
    fn edits(a: &[String], b: &[String]) -> usize {
        let mut row: Vec<_> = (0..=b.len()).collect();
        for (i, x) in a.iter().enumerate() {
            let mut diagonal = row[0];
            row[0] = i + 1;
            for (j, y) in b.iter().enumerate() {
                let deletion = row[j + 1];
                row[j + 1] = (diagonal + usize::from(x != y))
                    .min(deletion + 1)
                    .min(row[j] + 1);
                diagonal = deletion;
            }
        }
        row[b.len()]
    }
    let file = std::env::var("VYRRA_TEST_MODEL").unwrap();
    let id = std::env::var("VYRRA_TEST_MODEL_ID").unwrap_or_else(|_| "base".into());
    let ctx = load_model(
        super::catalog::find(&id).unwrap(),
        Path::new(&file),
        |_, _| Ok(()),
    )
    .unwrap();
    let corpus = fs::read_to_string(std::env::var("VYRRA_TEST_CORPUS").unwrap()).unwrap();
    let mut errors = [0; 2];
    let mut wall = [Duration::ZERO; 2];
    let (mut count, mut refs) = (0, 0);
    for line in corpus.lines() {
        let (path, reference) = line.split_once('\t').unwrap();
        let truth = words(reference);
        let audio = super::audio::read_wav(Path::new(path)).unwrap();
        for i in [count % 2, 1 - count % 2] {
            let start = Instant::now();
            let options = SpeechOptions::default();
            let result = if i == 0 {
                transcribe_heard(&ctx, &audio, &options).map(|r| r.0)
            } else {
                transcribe(&ctx, &audio, &options)
            };
            wall[i] += start.elapsed();
            let out = match result {
                Ok(s) => s,
                Err("No speech was detected.") => String::new(),
                Err(error) => panic!("{error}"),
            };
            errors[i] += edits(&truth, &words(&out));
        }
        refs += truth.len();
        count += 1;
    }
    assert!(refs > 0 && count > 0);
    println!(
        "Paired corpus: {count} clips, {refs} reference words; greedy/beam errors {errors:?}, elapsed {wall:?}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, ExitStatus, Stdio, exit};

    /// A status no test run ends with, so a child that never got to its end can't pass for one.
    const LEFT: i32 = 42;
    /// Runs one of the tests below again in a process of its own, with `flag` set.
    fn child(test: &str, flag: &str) -> ExitStatus {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("dictation::engine::tests::{test}")])
            .env(flag, "1")
            .stdout(Stdio::null())
            .status()
            .unwrap()
    }

    /// Whisper is busy when the process starts to leave, and more work waits behind it. That
    /// work must never get its turn, because whisper.cpp is torn down from then on. Leaving is
    /// for good, so this happens in a process of its own.
    #[test]
    fn work_waiting_for_its_turn_never_starts_once_the_process_leaves() {
        const CHILD: &str = "VYRRA_TEST_LEAVES_BUSY";
        const STARTED: i32 = 43;
        if std::env::var_os(CHILD).is_some() {
            let busy = whisper();
            std::thread::spawn(|| {
                let _turn = whisper();
                exit(STARTED);
            });
            // Long enough for that thread to be waiting for its turn.
            std::thread::sleep(Duration::from_millis(300));
            let leaving = std::thread::spawn(|| retire(Instant::now()));
            while !LEAVING.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(5));
            }
            drop(busy);
            leaving.join().unwrap();
            // The turn has been offered to whoever waited, with time to take it.
            std::thread::sleep(Duration::from_millis(300));
            exit(LEFT);
        }
        let ended = child(
            "work_waiting_for_its_turn_never_starts_once_the_process_leaves",
            CHILD,
        );
        assert_eq!(ended.code(), Some(LEFT), "{ended}");
    }

    /// Whisper is still at work when the last wait runs out. Tearing the process down under it
    /// crashes some of the time, so the process has to end on the spot instead: with the
    /// status it was given, and without running what was kept for an exit.
    #[test]
    fn a_process_ends_on_the_spot_when_whisper_cannot_stop_in_time() {
        const CHILD: &str = "VYRRA_TEST_LEAVES_STUCK";
        const RETURNED: i32 = 44;
        /// Stands for the teardown. An exit that runs it ends with this status instead.
        #[cfg(unix)]
        extern "C" fn teardown() {
            end_now(45)
        }
        if std::env::var_os(CHILD).is_some() {
            #[cfg(unix)]
            {
                unsafe extern "C" {
                    fn atexit(run: extern "C" fn()) -> std::ffi::c_int;
                }
                // SAFETY: `teardown` takes nothing and only ends the process.
                assert_eq!(unsafe { atexit(teardown) }, 0);
            }
            let _busy = whisper();
            leave(Instant::now(), Duration::from_millis(50), LEFT);
            end_now(RETURNED);
        }
        let ended = child(
            "a_process_ends_on_the_spot_when_whisper_cannot_stop_in_time",
            CHILD,
        );
        assert_eq!(ended.code(), Some(LEFT), "{ended}");
    }
}
