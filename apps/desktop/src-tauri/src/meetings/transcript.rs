//! Pure transcript helpers: where to cut live audio, speaker lines, echo removal and question context.
use std::collections::HashSet;

pub const RATE: usize = 16_000;
const FRAME: usize = 320; // 20 ms
const PAUSE_FRAMES: usize = 15; // 300 ms
/// Decode at a natural pause once this much audio is waiting.
pub const MIN_CHUNK: usize = RATE * 6;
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

/// Where the next chunk should end. Prefers the quietest 300 ms after [`MIN_CHUNK`] when it is
/// a real pause, and always cuts by [`MAX_CHUNK`]. `None` means keep listening.
pub fn split_point(pcm: &[f32]) -> Option<usize> {
    if pcm.len() < MIN_CHUNK {
        return None;
    }
    let frames: Vec<f32> = pcm.chunks(FRAME).map(energy).collect();
    let first = MIN_CHUNK / FRAME;
    let last = frames.len().min(MAX_CHUNK / FRAME);
    if last < first + PAUSE_FRAMES {
        return None;
    }
    let mut prefix = Vec::with_capacity(frames.len() + 1);
    prefix.push(0.0_f64);
    for e in &frames {
        prefix.push(prefix.last().unwrap() + f64::from(*e));
    }
    let mean = prefix[frames.len()] / frames.len() as f64;
    let (quiet, at) = (first..=last - PAUSE_FRAMES)
        .map(|i| {
            (
                (prefix[i + PAUSE_FRAMES] - prefix[i]) / PAUSE_FRAMES as f64,
                i,
            )
        })
        .fold(
            (f64::MAX, first),
            |best, w| if w.0 < best.0 { w } else { best },
        );
    let cut = ((at + PAUSE_FRAMES / 2) * FRAME).min(pcm.len());
    let pause = quiet <= f64::from(SPEECH) || quiet <= mean * 0.15;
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

/// Removes bracketed sound labels such as `[Music]` or `(silence)` that Whisper writes for non-speech.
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
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    out.chars().any(char::is_alphanumeric).then_some(out)
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .map(str::to_lowercase)
        .collect()
}

/// A microphone line that repeats what the other side said at the same moment is speaker echo.
fn is_echo(mine: &Line, others: &[&Line]) -> bool {
    let me = words(&mine.text);
    if me.len() < 3 {
        return false;
    }
    let slack = RATE * 2;
    let heard: HashSet<String> = others
        .iter()
        .filter(|o| {
            o.who == Who::Them && o.start <= mine.end + slack && mine.start <= o.end + slack
        })
        .flat_map(|o| words(&o.text))
        .collect();
    if heard.is_empty() {
        return false;
    }
    let shared = me.iter().filter(|w| heard.contains(*w)).count();
    shared * 10 >= me.len() * 7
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
            match line
                .strip_prefix('[')
                .and_then(|rest| rest.split_once("] "))
            {
                Some((time, text)) if time.bytes().all(|b| b.is_ascii_digit() || b == b':') => text,
                _ => line,
            }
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
