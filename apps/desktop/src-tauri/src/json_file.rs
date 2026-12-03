//! Reading the app's JSON files.
use serde::de::DeserializeOwned;
use std::io::Read;

/// Parses all of `source` as one JSON value.
///
/// The source is read whole first. `serde_json::from_reader` asks its reader for one byte at a
/// time, and on an open file every byte is a system call. The meeting scheduler reads its file
/// every second, so with two long transcripts in it an idle Vyrra kept about 9% of a processor
/// core busy, and more with every meeting.
pub fn parse<T: DeserializeOwned>(mut source: impl Read) -> Option<T> {
    let mut bytes = Vec::new();
    source.read_to_end(&mut bytes).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::parse;
    use serde_json::{Value, json};
    use std::io::{Read, Result};

    /// Hands out its bytes as a file would, and counts how often it was asked for some.
    struct Counted<'a> {
        bytes: &'a [u8],
        asked: usize,
    }
    impl Read for Counted<'_> {
        fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
            self.asked += 1;
            let n = buf.len().min(self.bytes.len());
            buf[..n].copy_from_slice(&self.bytes[..n]);
            self.bytes = &self.bytes[n..];
            Ok(n)
        }
    }

    #[test]
    fn a_long_file_is_not_read_a_byte_at_a_time() {
        let text = format!(r#"{{"transcript":"{}"}}"#, "word ".repeat(200_000));
        let mut source = Counted {
            bytes: text.as_bytes(),
            asked: 0,
        };
        let value: Value = parse(&mut source).unwrap();
        assert_eq!(value["transcript"].as_str().unwrap().len(), 1_000_000);
        assert!(
            source.asked < 1_000,
            "asked the source {} times for {} bytes",
            source.asked,
            text.len()
        );
    }

    #[test]
    fn anything_but_one_whole_value_is_refused() {
        assert_eq!(parse::<Value>(&b""[..]), None);
        assert_eq!(parse::<Value>(&br#"{"a":1"#[..]), None);
        assert_eq!(parse::<Value>(&br#"{"a":1} x"#[..]), None);
        assert_eq!(parse::<Value>(&b"\xff"[..]), None);
        assert_eq!(parse::<Value>(&b" {\"a\":1}\n"[..]), Some(json!({"a": 1})));
    }
}
