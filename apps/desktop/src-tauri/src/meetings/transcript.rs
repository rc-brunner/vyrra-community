//! Pure transcript helpers: where to cut live audio, speaker lines, echo removal and question context.
use std::collections::HashSet;

pub const RATE: usize = 16_000;
const FRAME: usize = 320; // 20 ms
const PAUSE_FRAMES: usize = 15; // 300 ms
/// A pause this long usually ends a sentence rather than a clause.
const LONG_PAUSE_FRAMES: usize = 25; // 500 ms
/// Decode at a natural pause once this much audio is waiting.
pub const MIN_CHUNK: usize = RATE * 6;
/// How long a chunk waits for a sentence to end before a shorter pause will do. Provisional
/// lines show the words meanwhile, so the saved lines can wait and read as sentences.
pub const PATIENT: usize = RATE * 12;
/// Never hold more than this before decoding, so text keeps appearing during long monologues.
pub const MAX_CHUNK: usize = RATE * 20;
/// Mean-square energy of a 20 ms frame that the speech engine treats as possible speech.
pub const SPEECH: f32 = 0.000_004;

fn energy(frame: &[f32]) -> f32 {
    frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32
}

pub fn has_sound(pcm: &[f32]) -> bool {
    pcm.chunks(FRAME).any(|f| energy(f) > SPEECH)
}

pub fn peak(pcm: &[f32]) -> f32 {
    pcm.iter().fold(0.0_f32, |m, s| m.max(s.abs())).min(1.0)
}

/// Frames in a row that count as sustained sound (100 ms). Clicks and key taps are shorter.
const RUN: usize = 5;
/// Sustained sound a chunk needs before it is decoded (140 ms). A reply as short as "Yep" has it.
const VOICED: usize = 7;

/// How much of a chunk is sustained sound well above its own noise floor, in samples. Room noise,
/// typing and clicks don't count.
pub fn voiced(pcm: &[f32]) -> usize {
    let frames: Vec<f32> = pcm.chunks(FRAME).map(energy).collect();
    if frames.len() < RUN {
        return 0;
    }
    let mut sorted = frames.clone();
    sorted.sort_by(f32::total_cmp);
    // The quietest tenth of a chunk is its noise floor: the gaps between words, or the room.
    let gate = (sorted[sorted.len() / 10] * 3.0).max(SPEECH);
    let (mut voiced, mut run) = (0, 0);
    for e in frames {
        if e > gate {
            run += 1;
            voiced += match run {
                r if r < RUN => 0,
                r if r == RUN => RUN,
                _ => 1,
            };
        } else {
            run = 0;
        }
    }
    voiced * FRAME
}

/// Whether a chunk holds enough of that sound to be speech. Whisper never sees one that doesn't,
/// so it can't invent phrases such as "See you next time!" from noise.
pub fn has_speech(pcm: &[f32]) -> bool {
    voiced(pcm) >= VOICED * FRAME
}

/// Where the next chunk should end. After [`MIN_CHUNK`] it ends at the first pause long enough
/// to close a sentence. After [`PATIENT`] the quietest 300 ms will do when it is a real pause,
/// and it always ends by [`MAX_CHUNK`]. `None` means keep listening.
pub fn split_point(pcm: &[f32]) -> Option<usize> {
    if pcm.len() < MIN_CHUNK {
        return None;
    }
    let frames: Vec<f32> = pcm.chunks(FRAME).map(energy).collect();
    let first = MIN_CHUNK / FRAME;
    let last = frames.len().min(MAX_CHUNK / FRAME);
    let mut prefix = Vec::with_capacity(frames.len() + 1);
    prefix.push(0.0_f64);
    for e in &frames {
        prefix.push(prefix.last().unwrap() + f64::from(*e));
    }
    let mean = prefix[frames.len()] / frames.len() as f64;
    // The quietest stretch of `width` frames: where it would cut, and whether it is a real pause.
    let quietest = |width: usize| {
        if last < first + width {
            return None;
        }
        let (quiet, at) = (first..=last - width)
            .map(|i| ((prefix[i + width] - prefix[i]) / width as f64, i))
            .fold(
                (f64::MAX, first),
                |best, w| if w.0 < best.0 { w } else { best },
            );
        let pause = quiet <= f64::from(SPEECH) || quiet <= mean * 0.15;
        Some((((at + width / 2) * FRAME).min(pcm.len()), pause))
    };
    if let Some((cut, true)) = quietest(LONG_PAUSE_FRAMES) {
        return Some(cut);
    }
    if pcm.len() < PATIENT {
        return None;
    }
    let (cut, pause) = quietest(PAUSE_FRAMES)?;
    (pause || pcm.len() >= MAX_CHUNK).then_some(cut)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Me,
    Them,
}
impl Who {
    pub fn label(self) -> &'static str {
        match self {
            Who::Me => "Me",
            Who::Them => "Them",
        }
    }
}

/// One decoded chunk. Positions are samples of recorded (unpaused) time.
#[derive(Clone, Debug)]
pub struct Line {
    pub who: Who,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

pub fn clock(samples: usize) -> String {
    let s = samples / RATE;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// Saved form: one `[mm:ss] Me: text` line per chunk, in spoken order.
pub fn render(lines: &[Line]) -> String {
    let mut sorted: Vec<&Line> = lines.iter().collect();
    sorted.sort_by_key(|l| l.start);
    sorted
        .iter()
        .map(|l| format!("[{}] {}: {}", clock(l.start), l.who.label(), l.text))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Removes what Whisper writes that nobody said: bracketed sound labels such as `[Music]` or
/// `(silence)`, and the `>>` it puts where the speaker changes.
pub fn clean(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0_i32;
    for c in text.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' if depth > 0 => depth -= 1,
            '♪' => {}
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out
        .split_whitespace()
        .map(|word| {
            if word.starts_with(">>") {
                word.trim_start_matches('>')
            } else {
                word
            }
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    without_filler(&out)
}

/// Cleans a provisional line. The audio behind it stops mid-sentence, where Whisper likes to
/// finish with one of its sign-offs, so a trailing one is cut off too.
pub fn clean_partial(text: &str) -> Option<String> {
    let text = clean(text)?;
    let mut words: Vec<&str> = text.split_whitespace().collect();
    // The longest sign-off is seven words. A hyphenated one can sit in fewer.
    while let Some(n) = (1..=words.len().min(7)).find(|n| {
        let tail = comparable(&words[words.len() - n..].join(" "));
        FILLER.contains(&tail.as_str())
    }) {
        words.truncate(words.len() - n);
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// Sentences Whisper writes over silence or noise, compared by [`comparable`].
const FILLER: [&str; 12] = [
    "see you next time",
    "ill see you next time",
    "see you in the next video",
    "ill see you in the next video",
    "thank you for watching",
    "thanks for watching",
    "thank you so much for watching",
    "thank you very much for watching",
    "please subscribe",
    "like and subscribe",
    "please like and subscribe",
    "subscribe to my channel",
];
/// Parting words that are filler only when a chunk says nothing else. Whisper writes them over
/// coughs and bumps far more often than anyone says them alone, so a real lone "Thanks." is lost.
const FILLER_ALONE: [&str; 6] = [
    "you",
    "thank you",
    "thank you very much",
    "thanks",
    "bye",
    "bye bye",
];

/// Lower-case words without punctuation, so "I’ll see you next time!" reads "ill see you next time"
/// and "Bye-bye." reads "bye bye".
fn comparable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split(|c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—')) {
        let start = out.len();
        if start > 0 {
            out.push(' ');
        }
        out.extend(
            word.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase),
        );
        // Punctuation alone is not a word. Take back its space too.
        if out.len() == start + usize::from(start > 0) {
            out.truncate(start);
        }
    }
    out
}

/// Splits after `.`, `!`, `?` or `…` followed by a space, so "3.5" stays whole.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?' | '…')
            && chars.peek().is_none_or(|&(_, n)| n.is_whitespace())
        {
            let end = i + c.len_utf8();
            let sentence = text[start..end].trim();
            if !sentence.is_empty() {
                out.push(sentence);
            }
            start = end;
        }
    }
    let rest = text[start..].trim();
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

/// Drops sentences Whisper invents over silence, and the repeats when it loops on one sentence.
/// `None` when nothing real is left.
fn without_filler(text: &str) -> Option<String> {
    // Each kept sentence with its comparable form.
    let mut kept: Vec<(String, &str)> = Vec::new();
    // How many times in a row the last kept sentence has come up.
    let mut run = 0;
    for sentence in sentences(text) {
        let key = comparable(sentence);
        if key.is_empty() || FILLER.contains(&key.as_str()) {
            continue;
        }
        let repeat = kept.last().is_some_and(|(last, _)| *last == key);
        run = if repeat { run + 1 } else { 1 };
        match run {
            // Said twice is emphasis: "No. No."
            1 | 2 => kept.push((key, sentence)),
            // A third time in a row is the model looping. Keep the first alone.
            3 => {
                kept.pop();
            }
            _ => {}
        }
    }
    if kept
        .iter()
        .all(|(key, _)| FILLER_ALONE.contains(&key.as_str()))
    {
        return None;
    }
    Some(
        kept.iter()
            .map(|(_, sentence)| *sentence)
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// A saved line's `mm:ss` stamp and the rest, or `None` for a line saved without one.
fn stamped(line: &str) -> Option<(&str, &str)> {
    let (time, rest) = line.strip_prefix('[')?.split_once("] ")?;
    time.bytes()
        .all(|b| b.is_ascii_digit() || b == b':')
        .then_some((time, rest))
}

/// A saved transcript without filler, for display and for the writing model. Notes saved before
/// [`clean`] removed filler keep their original text on disk.
pub fn tidy(transcript: &str) -> String {
    transcript
        .lines()
        .filter_map(|line| {
            let line = line.trim_end();
            // "[mm:ss] Who: words": keep the prefix and filter the words.
            let at = stamped(line)
                .and_then(|(_, rest)| rest.split_once(": "))
                .map(|(_, words)| line.len() - words.len());
            match at {
                Some(at) => {
                    without_filler(&line[at..]).map(|words| format!("{}{words}", &line[..at]))
                }
                None if line.trim().is_empty() => None,
                None => Some(line.to_owned()),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .map(str::to_lowercase)
        .collect()
}

/// How many of a microphone line's words the other side said at the same moment, out of how
/// many it has.
fn overheard(mine: &Line, others: &[&Line]) -> (usize, usize) {
    let me = words(&mine.text);
    let slack = RATE * 2;
    let heard: HashSet<String> = others
        .iter()
        .filter(|o| {
            o.who == Who::Them && o.start <= mine.end + slack && mine.start <= o.end + slack
        })
        .flat_map(|o| words(&o.text))
        .collect();
    (me.iter().filter(|w| heard.contains(*w)).count(), me.len())
}

/// A microphone line that repeats what the other side said at the same moment is speaker echo.
pub fn is_echo(mine: &Line, others: &[&Line]) -> bool {
    let (shared, all) = overheard(mine, others);
    all >= 3 && shared * 10 >= all * 7
}

/// The same for a provisional line, which also goes when it is a word or two the other side
/// said. A real "Yes" spoken over theirs comes back with the saved line.
pub fn is_soft_echo(mine: &Line, others: &[&Line]) -> bool {
    let (shared, all) = overheard(mine, others);
    is_echo(mine, others) || (all > 0 && shared == all)
}

/// Adds a decoded line and keeps the transcript free of microphone echoes of the other side.
pub fn add(lines: &mut Vec<Line>, line: Line) {
    match line.who {
        Who::Me => {
            let echo = is_echo(&line, &lines.iter().collect::<Vec<_>>());
            if !echo {
                lines.push(line);
            }
        }
        Who::Them => {
            let heard = [&line];
            lines.retain(|l| l.who == Who::Them || !is_echo(l, &heard));
            lines.push(line);
        }
    }
}

/// Transcript text without timestamps, for the writing model.
pub fn plain(transcript: &str) -> Vec<&str> {
    transcript
        .lines()
        .map(|line| {
            let line = line.trim();
            stamped(line).map_or(line, |(_, text)| text)
        })
        .filter(|l| !l.is_empty())
        .collect()
}

/// Splits lines into pieces of at most `limit` bytes, breaking long lines at word boundaries.
pub fn pieces(lines: &[&str], limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut piece = String::new();
    let push = |text: &str, piece: &mut String, out: &mut Vec<String>| {
        if !piece.is_empty() && piece.len() + text.len() + 1 > limit {
            out.push(std::mem::take(piece));
        }
        if !piece.is_empty() {
            piece.push('\n');
        }
        piece.push_str(text);
    };
    for line in lines {
        if line.len() <= limit {
            push(line, &mut piece, &mut out);
            continue;
        }
        let mut part = String::new();
        for word in line.split_whitespace() {
            if !part.is_empty() && part.len() + word.len() + 1 > limit {
                push(&std::mem::take(&mut part), &mut piece, &mut out);
            }
            if !part.is_empty() {
                part.push(' ');
            }
            part.extend(word.chars().take(limit));
        }
        if !part.is_empty() {
            push(&part, &mut piece, &mut out);
        }
    }
    if !piece.is_empty() {
        out.push(piece);
    }
    out
}

const IGNORED: &[&str] = &[
    "the", "and", "for", "are", "was", "were", "what", "when", "where", "who", "why", "how", "did",
    "does", "this", "that", "with", "about", "from", "have", "has", "had", "you", "your", "they",
    "them", "their", "there", "which", "will", "would", "could", "should", "can", "say", "said",
    "tell", "meeting", "call", "anything", "any", "our", "out", "into",
];

fn bounded(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_owned(),
    }
}

/// Numbered sources for a question: the user's notes, the generated notes, then the transcript
/// lines that share the most words with the question (with neighbours), in spoken order.
pub fn context(question: &str, mine: &str, notes: &str, transcript: &str, budget: usize) -> String {
    let mut sources: Vec<String> = Vec::new();
    if !mine.trim().is_empty() {
        sources.push(format!("My notes: {}", bounded(mine.trim(), 1500)));
    }
    if !notes.trim().is_empty() {
        sources.push(format!("Meeting notes: {}", bounded(notes.trim(), 2500)));
    }
    let keys: HashSet<String> = words(question)
        .into_iter()
        .filter(|w| w.chars().count() >= 3 && !IGNORED.contains(&w.as_str()))
        .collect();
    let lines: Vec<&str> = plain(transcript);
    let score = |line: &str| {
        words(line)
            .iter()
            .filter(|w| {
                keys.iter().any(|k| {
                    w.starts_with(k.as_str()) || (w.len() >= 4 && k.starts_with(w.as_str()))
                })
            })
            .count()
    };
    let mut used: usize = sources.iter().map(String::len).sum();
    let mut chosen = vec![false; lines.len()];
    let mut ranked: Vec<(usize, usize)> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| (score(l), i))
        .filter(|(s, _)| *s > 0)
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let order: Vec<usize> = if ranked.is_empty() {
        (0..lines.len()).collect()
    } else {
        ranked
            .iter()
            .flat_map(|(_, i)| [*i, i.saturating_sub(1), (*i + 1).min(lines.len() - 1)])
            .collect()
    };
    for i in order {
        if chosen[i] {
            continue;
        }
        if used + lines[i].len() > budget {
            break;
        }
        used += lines[i].len();
        chosen[i] = true;
    }
    sources.extend(
        lines
            .iter()
            .zip(chosen)
            .filter(|(_, c)| *c)
            .map(|(l, _)| (*l).to_owned()),
    );
    sources
        .iter()
        .enumerate()
        .map(|(i, s)| format!("[{}] {s}", i + 1))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(seconds: f32, level: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize)
            .map(|i| level * ((i as f32) * 0.07).sin())
            .collect()
    }
    #[test]
    fn chunks_end_at_pauses_and_never_grow_without_bound() {
        assert_eq!(split_point(&tone(5.0, 0.3)), None);
        let mut speech = tone(7.0, 0.3);
        speech.extend(vec![0.0; RATE / 2]);
        speech.extend(tone(2.0, 0.3));
        let cut = split_point(&speech).expect("a pause after six seconds");
        assert!((7 * RATE..=7 * RATE + RATE / 2).contains(&cut), "{cut}");
        assert_eq!(split_point(&tone(12.0, 0.3)), None);
        // A breath between clauses doesn't end a chunk while its sentence may still finish.
        let mut clause = tone(7.0, 0.3);
        clause.extend(vec![0.0; RATE * 3 / 10]);
        clause.extend(tone(2.0, 0.3));
        assert_eq!(split_point(&clause), None);
        clause.extend(tone(3.0, 0.3));
        let cut = split_point(&clause).expect("a short pause, after waiting for a longer one");
        assert!(
            (7 * RATE..=7 * RATE + RATE * 3 / 10).contains(&cut),
            "{cut}"
        );
        let long = tone(20.5, 0.3);
        let cut = split_point(&long).expect("forced cut");
        assert!((MIN_CHUNK..=MAX_CHUNK).contains(&cut));
        assert!(!has_sound(&[0.0_f32; RATE]));
        assert!(has_sound(&tone(0.5, 0.2)));
    }
    #[test]
    fn microphone_echoes_of_the_call_are_dropped_in_either_order() {
        let at = |who, s: usize, text: &str| Line {
            who,
            start: s * RATE,
            end: (s + 6) * RATE,
            text: text.into(),
        };
        let mut lines = Vec::new();
        add(
            &mut lines,
            at(
                Who::Them,
                0,
                "Can everyone see the quarterly roadmap slide?",
            ),
        );
        add(
            &mut lines,
            at(Who::Me, 1, "can everyone see the quarterly roadmap"),
        );
        add(
            &mut lines,
            at(Who::Me, 8, "Yes, I can see it. Let's start with hiring."),
        );
        assert_eq!(lines.len(), 2);
        let mut lines = Vec::new();
        add(
            &mut lines,
            at(Who::Me, 30, "we should ship the beta on Friday"),
        );
        add(
            &mut lines,
            at(Who::Them, 31, "We should ship the beta on Friday."),
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].who, Who::Them);
        let mut lines = Vec::new();
        add(
            &mut lines,
            at(Who::Them, 0, "We should ship the beta on Friday."),
        );
        add(
            &mut lines,
            at(Who::Me, 90, "we should ship the beta on Friday"),
        );
        assert_eq!(lines.len(), 2, "the same words much later are not an echo");
        assert_eq!(
            render(&lines),
            "[00:00] Them: We should ship the beta on Friday.\n[01:30] Me: we should ship the beta on Friday"
        );
    }
    /// Deterministic noise in [-amp, amp].
    fn noise(len: usize, amp: f32, mut seed: u32) -> Vec<f32> {
        (0..len)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1 << 24) as f32 * 2.0 * amp - amp
            })
            .collect()
    }
    /// Adds a 220 Hz voice-like tone to `pcm`.
    fn voice(pcm: &mut [f32], from: usize, len: usize, amp: f32) {
        for (i, s) in pcm[from..from + len].iter_mut().enumerate() {
            *s += amp * (i as f32 * 220.0 * std::f32::consts::TAU / RATE as f32).sin();
        }
    }
    #[test]
    fn room_noise_and_clicks_are_not_speech() {
        assert!(!has_speech(&vec![0.0; RATE * 2]));
        // Steady room noise passes the old any-frame test but holds no speech.
        let room = noise(RATE * 6, 0.01, 7);
        assert!(has_sound(&room));
        assert!(!has_speech(&room));
        // Typing: 10 ms clicks every quarter second.
        let mut typing = noise(RATE * 6, 0.001, 9);
        for at in (0..typing.len() - 160).step_by(RATE / 4) {
            typing[at..at + 160].iter_mut().for_each(|s| *s += 0.5);
        }
        assert!(!has_speech(&typing));
        // One knock on the desk: 60 ms.
        let mut knock = noise(RATE * 6, 0.001, 15);
        voice(&mut knock, RATE * 2, RATE * 3 / 50, 0.3);
        assert!(!has_speech(&knock));
    }
    #[test]
    fn a_one_word_reply_is_speech() {
        // Six seconds of listening with a single "Yep": 200 ms, wherever it falls in a frame.
        for offset in [0, FRAME / 2, FRAME - 1] {
            let mut reply = noise(RATE * 6, 0.001, 17);
            voice(&mut reply, RATE * 3 + offset, RATE / 5, 0.05);
            assert!(has_speech(&reply), "offset {offset}");
        }
        // "OK": two short syllables with a stop between them.
        let mut ok = noise(RATE * 6, 0.001, 19);
        voice(&mut ok, RATE * 3, RATE * 7 / 50, 0.05);
        voice(&mut ok, RATE * 3 + RATE / 5, RATE * 7 / 50, 0.05);
        assert!(has_speech(&ok));
    }
    #[test]
    fn sustained_voices_are_speech_even_when_quiet() {
        let mut talk = noise(RATE * 6, 0.001, 11);
        voice(&mut talk, RATE, RATE * 2 / 5, 0.1);
        voice(&mut talk, RATE * 3, RATE * 2 / 5, 0.1);
        assert!(has_speech(&talk));
        let mut quiet = vec![0.0; RATE * 6];
        voice(&mut quiet, RATE * 2, RATE * 2 / 5, 0.005);
        assert!(has_speech(&quiet));
        // Continuous talking with no pause still counts.
        let mut steady = noise(RATE * 6, 0.002, 13);
        for at in (0..RATE * 6 - RATE / 5).step_by(RATE / 4) {
            voice(&mut steady, at, RATE / 5, 0.08);
        }
        assert!(has_speech(&steady));
    }
    #[test]
    fn invented_filler_is_dropped_and_real_words_kept() {
        assert_eq!(clean("See you next time!"), None);
        assert_eq!(clean(" Thank you. "), None);
        assert_eq!(clean("I’ll see you next time."), None);
        assert_eq!(
            clean("We ship Friday. See you next time!"),
            Some("We ship Friday.".into())
        );
        assert_eq!(
            clean("The price is 3.5 million. Thanks for watching!"),
            Some("The price is 3.5 million.".into())
        );
        assert_eq!(clean("Okay, thank you."), Some("Okay, thank you.".into()));
        assert_eq!(
            clean("I'm going to go. I'm going to go. I'm going to go."),
            Some("I'm going to go.".into())
        );
        assert_eq!(
            clean("Yeah. Yeah. Yeah. Yeah. Okay."),
            Some("Yeah. Okay.".into())
        );
        // Said twice is the speaker's emphasis, not the model looping.
        assert_eq!(clean("No. No."), Some("No. No.".into()));
        assert_eq!(
            clean("Zero. Zero. Seven."),
            Some("Zero. Zero. Seven.".into())
        );
        // Parting words alone are what the model writes over noise, however many there are.
        assert_eq!(clean("Thank you. Thank you."), None);
        assert_eq!(clean("Thanks. Bye-bye."), None);
        assert_eq!(clean("Bye-bye!"), None);
        assert_eq!(
            clean("Thanks. Talk tomorrow."),
            Some("Thanks. Talk tomorrow.".into())
        );
        // The cost: a video sign-off is removed even on the rare occasion someone says it.
        assert_eq!(
            clean("Alright, thanks everyone. See you next time."),
            Some("Alright, thanks everyone.".into())
        );
        assert_eq!(
            tidy(
                "[00:01] Me: Hello. See you next time!\n[00:07] Me: See you next time!\n\n[00:13] Them: Budget is approved.\nMicrophone: legacy line"
            ),
            "[00:01] Me: Hello.\n[00:13] Them: Budget is approved.\nMicrophone: legacy line"
        );
        // Only a time in the brackets marks a saved line. Anything else is left exactly as it is.
        assert_eq!(
            tidy("[Speaker] Sam: Thank you."),
            "[Speaker] Sam: Thank you."
        );
    }
    #[test]
    fn a_provisional_line_loses_the_sign_off_whisper_adds_to_unfinished_speech() {
        assert_eq!(
            clean_partial("Okay, we keep the app free and we'll see you in the next video."),
            Some("Okay, we keep the app free and we'll".into())
        );
        assert_eq!(
            clean_partial("So the plan is, thank you so much for watching!"),
            Some("So the plan is,".into())
        );
        // One sign-off after another, and nothing else.
        assert_eq!(
            clean_partial("Please subscribe. Thanks for watching."),
            None
        );
        assert_eq!(clean_partial("I'll see you in the next video"), None);
        // Words that only resemble one stay, and so does everything a saved line keeps.
        assert_eq!(
            clean_partial("I watched the next video twice"),
            Some("I watched the next video twice".into())
        );
        assert_eq!(
            clean_partial("Okay, thank you."),
            Some("Okay, thank you.".into())
        );
        assert_eq!(clean_partial(" [Music] "), None);
    }
    #[test]
    fn a_provisional_line_is_echo_even_when_it_is_a_word_or_two() {
        let at = |who, s: usize, text: &str| Line {
            who,
            start: s * RATE,
            end: (s + 6) * RATE,
            text: text.into(),
        };
        let theirs = at(Who::Them, 0, "Okay. Then let's talk about pricing.");
        let said = |text: &str| at(Who::Me, 1, text);
        assert!(is_soft_echo(&said("Okay."), &[&theirs]));
        assert!(is_soft_echo(
            &said("okay then let's talk about"),
            &[&theirs]
        ));
        // A saved line that short is kept: it may be the user agreeing.
        assert!(!is_echo(&said("Okay."), &[&theirs]));
        assert!(!is_soft_echo(&said("Sure."), &[&theirs]));
        assert!(!is_soft_echo(&said("Okay, sure."), &[&theirs]));
        // Much later, the same word is the user's own.
        assert!(!is_soft_echo(&at(Who::Me, 30, "Okay."), &[&theirs]));
    }
    #[test]
    fn sound_labels_are_not_speech() {
        assert_eq!(clean(" [Music] "), None);
        assert_eq!(clean("(silence) ♪"), None);
        assert_eq!(
            clean("[BLANK_AUDIO] Hello there."),
            Some("Hello there.".into())
        );
        assert_eq!(clock(RATE * 3725), "1:02:05");
    }
    #[test]
    fn speaker_change_arrows_are_not_words() {
        assert_eq!(
            clean(">> Should we ask him? >> Right, I see."),
            Some("Should we ask him? Right, I see.".into())
        );
        assert_eq!(clean(">>Hello there."), Some("Hello there.".into()));
        assert_eq!(clean(">> >>>"), None);
        // One sign alone is not Whisper's marker.
        assert_eq!(clean("A > B."), Some("A > B.".into()));
        assert_eq!(clean_partial(">> And then"), Some("And then".into()));
        // A sign-off behind a marker is still a sign-off.
        assert_eq!(clean(">> Thanks for watching!"), None);
    }
    #[test]
    fn plain_text_pieces_and_question_context() {
        let t = "[00:01] Me: The launch moves to Friday.\n[00:09] Them: Budget is approved.\nMicrophone: legacy line";
        assert_eq!(
            plain(t),
            vec![
                "Me: The launch moves to Friday.",
                "Them: Budget is approved.",
                "Microphone: legacy line"
            ]
        );
        let p = pieces(&["aaaa", "bbbb", "cccc"], 9);
        assert_eq!(p, vec!["aaaa\nbbbb", "cccc"]);
        let long = "word ".repeat(10);
        assert!(pieces(&[long.trim()], 12).iter().all(|p| p.len() <= 12));
        let c = context("When is the launch?", "", "", t, 1000);
        assert!(c.starts_with("[1] Me: The launch moves to Friday."));
        let tight = context("When is the launch?", "", "", t, 40);
        assert!(!tight.contains("Budget"));
        let all = context("Summarize", "my notes", "", t, 1000);
        assert!(all.starts_with("[1] My notes: my notes") && all.contains("Budget"));
    }
}
