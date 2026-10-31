//! Text decoding and encoding: BOM sniffing, UTF-8, legacy encodings via detection,
//! binary-content rejection, and line-ending handling.

use chardetng::EncodingDetector;
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};

/// How many leading bytes are inspected when deciding whether content is text.
const SAMPLE_LEN: usize = 8192;
/// Share of control bytes in the sample above which content is treated as binary.
const CONTROL_RATIO_LIMIT: f64 = 0.10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::CrLf => "CRLF",
            LineEnding::Cr => "CR",
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::CrLf => "\r\n",
            LineEnding::Cr => "\r",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// Contains NUL bytes or mostly control characters.
    Binary,
    /// Not valid in the detected encoding, so decoding would lose data.
    Undecodable(&'static str),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::Binary => f.write_str("binary file (not text)"),
            DecodeError::Undecodable(name) => {
                write!(f, "contents are not valid {name} text")
            }
        }
    }
}

impl std::error::Error for DecodeError {}

/// Text plus the facts needed to write it back byte-for-byte equivalent.
#[derive(Debug, Clone)]
pub struct Decoded {
    /// Line endings normalised to `\n`, trailing newline removed.
    pub text: String,
    pub encoding: &'static Encoding,
    pub bom: bool,
    pub line_ending: LineEnding,
    /// The file ended with a line terminator.
    pub trailing_newline: bool,
    /// The file used more than one line-ending style (it is saved with the dominant one).
    pub mixed_endings: bool,
}

fn looks_binary(sample: &[u8]) -> bool {
    if sample.is_empty() {
        return false;
    }
    if sample.contains(&0) {
        return true;
    }
    let controls = sample
        .iter()
        .filter(|&&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0c | 0x1b | 0x08))
        .count();
    controls as f64 / sample.len() as f64 > CONTROL_RATIO_LIMIT
}

/// Decodes file contents, refusing anything that is not faithfully representable as text.
pub fn decode(bytes: &[u8]) -> Result<Decoded, DecodeError> {
    let (raw, encoding, bom) = if let Some((enc, len)) = Encoding::for_bom(bytes) {
        let body = &bytes[len..];
        let text = enc
            .decode_without_bom_handling_and_without_replacement(body)
            .ok_or(DecodeError::Undecodable(enc.name()))?;
        (text.into_owned(), enc, true)
    } else {
        let sample = &bytes[..bytes.len().min(SAMPLE_LEN)];
        if looks_binary(sample) {
            return Err(DecodeError::Binary);
        }
        match std::str::from_utf8(bytes) {
            Ok(s) => (s.to_owned(), UTF_8, false),
            Err(_) => {
                let mut detector = EncodingDetector::new();
                detector.feed(bytes, true);
                let enc = detector.guess(None, true);
                let text = enc
                    .decode_without_bom_handling_and_without_replacement(bytes)
                    .ok_or(DecodeError::Undecodable(enc.name()))?;
                (text.into_owned(), enc, false)
            }
        }
    };
    Ok(normalise(raw, encoding, bom))
}

fn normalise(raw: String, encoding: &'static Encoding, bom: bool) -> Decoded {
    let crlf = raw.matches("\r\n").count();
    let lf = raw.matches('\n').count() - crlf;
    let cr = raw.matches('\r').count() - crlf;
    let line_ending = if crlf >= lf && crlf >= cr && crlf > 0 {
        LineEnding::CrLf
    } else if cr > lf && cr > crlf {
        LineEnding::Cr
    } else {
        LineEnding::Lf
    };
    let styles = [crlf, lf, cr].iter().filter(|&&n| n > 0).count();
    let mut text = match line_ending {
        LineEnding::Lf => raw,
        LineEnding::CrLf => raw.replace("\r\n", "\n"),
        LineEnding::Cr => raw.replace("\r\n", "\n").replace('\r', "\n"),
    };
    let trailing_newline = text.ends_with('\n');
    if trailing_newline {
        text.pop();
    }
    Decoded {
        text,
        encoding,
        bom,
        line_ending,
        trailing_newline,
        mixed_endings: styles > 1,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmappable(pub &'static str);

impl std::fmt::Display for Unmappable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "text has characters that {} cannot represent", self.0)
    }
}

impl std::error::Error for Unmappable {}

/// Re-applies line endings, the trailing newline, the BOM and the encoding.
pub fn encode(
    text: &str,
    encoding: &'static Encoding,
    bom: bool,
    line_ending: LineEnding,
    trailing_newline: bool,
) -> Result<Vec<u8>, Unmappable> {
    let mut s = if line_ending == LineEnding::Lf {
        text.to_owned()
    } else {
        text.replace('\n', line_ending.as_str())
    };
    if trailing_newline {
        s.push_str(line_ending.as_str());
    }
    let mut out = Vec::with_capacity(s.len() + 4);
    if encoding == UTF_16LE || encoding == UTF_16BE {
        let le = encoding == UTF_16LE;
        if bom {
            out.extend(if le { [0xFF, 0xFE] } else { [0xFE, 0xFF] });
        }
        for unit in s.encode_utf16() {
            out.extend(if le {
                unit.to_le_bytes()
            } else {
                unit.to_be_bytes()
            });
        }
        return Ok(out);
    }
    if bom && encoding == UTF_8 {
        out.extend([0xEF, 0xBB, 0xBF]);
    }
    if encoding == UTF_8 {
        out.extend(s.as_bytes());
        return Ok(out);
    }
    let (bytes, _, had_errors) = encoding.encode(&s);
    if had_errors {
        return Err(Unmappable(encoding.name()));
    }
    out.extend(bytes.iter());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(bytes: &[u8]) {
        let d = decode(bytes).unwrap();
        let out = encode(
            &d.text,
            d.encoding,
            d.bom,
            d.line_ending,
            d.trailing_newline,
        )
        .unwrap();
        assert_eq!(out, bytes, "round trip of {bytes:?}");
    }

    #[test]
    fn utf8_unicode_roundtrips() {
        roundtrip("héllo wörld 日本語 🦀\n".as_bytes());
        roundtrip(b"");
        roundtrip(b"no trailing newline");
        roundtrip(b"\n\n");
    }

    #[test]
    fn line_endings_are_detected_and_preserved() {
        let d = decode(b"a\r\nb\r\nc\r\n").unwrap();
        assert_eq!(d.line_ending, LineEnding::CrLf);
        assert_eq!(d.text, "a\nb\nc");
        roundtrip(b"a\r\nb\r\nc\r\n");
        roundtrip(b"a\rb\rc");
        roundtrip(b"a\nb\n");
    }

    #[test]
    fn mixed_endings_are_flagged_and_normalised() {
        let d = decode(b"a\r\nb\r\nc\n").unwrap();
        assert!(d.mixed_endings);
        assert_eq!(d.line_ending, LineEnding::CrLf);
    }

    #[test]
    fn bom_encodings_roundtrip() {
        roundtrip(b"\xEF\xBB\xBFhello\n");
        roundtrip(b"\xFF\xFEh\0i\0\n\0");
        roundtrip(b"\xFE\xFF\0h\0i\0\n");
    }

    #[test]
    fn legacy_encoding_is_detected_and_roundtrips() {
        // "café résumé naïve" in windows-1252 / latin-1.
        let bytes = b"caf\xe9 r\xe9sum\xe9 na\xefve\n";
        let d = decode(bytes).unwrap();
        assert!(d.text.contains("café"));
        assert_ne!(d.encoding, UTF_8);
        roundtrip(bytes);
    }

    #[test]
    fn binary_is_rejected() {
        assert_eq!(
            decode(b"\x7fELF\x02\x01\0\0\0\0").unwrap_err(),
            DecodeError::Binary
        );
        let png = [
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d,
        ];
        assert_eq!(decode(&png).unwrap_err(), DecodeError::Binary);
        let ctrl: Vec<u8> = (1..8u8).cycle().take(200).collect();
        assert_eq!(decode(&ctrl).unwrap_err(), DecodeError::Binary);
    }

    #[test]
    fn unmappable_text_is_refused_not_lossy() {
        let enc = Encoding::for_label(b"windows-1252").unwrap();
        assert!(encode("日本", enc, false, LineEnding::Lf, false).is_err());
        assert!(encode("café", enc, false, LineEnding::Lf, false).is_ok());
    }
}
