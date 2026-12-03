//! The wire format: what a probe writes, whatever carries it out.
//!
//! ```text
//! function <TAB> arguments <TAB> result <EOL>
//! ```
//!
//! `\\`, `\t`, `\r` and `\n` are escaped inside a field. A line ends in LF,
//! CR or CRLF. A function of `#` is a note: the records after it are of its
//! section. The last line is the end marker, function `#end` and result
//! `ok`; a run without one did not finish (`SPEC.md`, 6.3).
//!
//! One parser serves every project, and `vectors/wire.json` holds it, and
//! each project's own `probe.h`, to the same cases.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The function of a note.
pub const NOTE: &str = "#";
/// The function of the end marker.
pub const END: &str = "#end";

/// One observation a probe wrote: the record every Loom's fixtures hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub function: String,
    pub args: String,
    pub result: String,
    /// The note the record came after, where there was one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

impl Record {
    pub fn new(function: &str, args: &str, result: &str) -> Self {
        Self {
            function: function.into(),
            args: args.into(),
            result: result.into(),
            section: None,
        }
    }
}

/// The bytes a guest writes its text in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Encoding {
    /// Seven bits; a byte above them is refused.
    #[default]
    Ascii,
    /// ISO 8859-1: every byte is the character of its number.
    Latin1,
}

/// Why a probe's output was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    /// Nothing was written at all: the probe did not start, or what it
    /// stands on is broken.
    Silent,
    /// Records came, and the end marker did not.
    Truncated { records: usize },
    /// A line that is not three fields.
    Fields { line: usize, found: usize },
    /// A backslash before something that is not `\`, `t`, `r` or `n`.
    Escape { line: usize },
    /// A byte the encoding has no character for.
    Encoding { line: usize, byte: u8 },
    /// Something after the end marker.
    AfterEnd { line: usize },
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Silent => write!(f, "nothing was written"),
            Self::Truncated { records } => write!(f, "{records} records and no end marker"),
            Self::Fields { line, found } => write!(f, "line {line}: {found} fields, not 3"),
            Self::Escape { line } => write!(f, "line {line}: a backslash that escapes nothing"),
            Self::Encoding { line, byte } => {
                write!(f, "line {line}: byte {byte:#04x} is not of the encoding")
            }
            Self::AfterEnd { line } => write!(f, "line {line}: written after the end marker"),
        }
    }
}

impl std::error::Error for WireError {}

/// Reads a probe's whole output: its records, each with its section, the
/// notes and the end marker taken out.
pub fn parse(bytes: &[u8], encoding: Encoding) -> Result<Vec<Record>, WireError> {
    let mut records = Vec::new();
    let mut section = None;
    let mut ended = false;
    let mut wrote = false;

    for (index, line) in lines(bytes).enumerate() {
        let number = index + 1;
        if line.is_empty() {
            continue;
        }
        wrote = true;
        if ended {
            return Err(WireError::AfterEnd { line: number });
        }
        let fields: Vec<&[u8]> = line.split(|&b| b == b'\t').collect();
        let [function, args, result] = fields[..] else {
            return Err(WireError::Fields {
                line: number,
                found: fields.len(),
            });
        };
        let function = field(function, encoding, number)?;
        let args = field(args, encoding, number)?;
        let result = field(result, encoding, number)?;

        if function == END && result == "ok" {
            ended = true;
        } else if function == NOTE {
            section = Some(if result.is_empty() { args } else { result });
        } else {
            records.push(Record {
                function,
                args,
                result,
                section: section.clone(),
            });
        }
    }

    match (ended, wrote) {
        (true, _) => Ok(records),
        (false, false) => Err(WireError::Silent),
        (false, true) => Err(WireError::Truncated {
            records: records.len(),
        }),
    }
}

/// A field as it is written: the four characters that would break a record
/// escaped.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out
}

/// A record as a probe writes it, its line ended with LF.
pub fn line(record: &Record) -> String {
    format!(
        "{}\t{}\t{}\n",
        escape(&record.function),
        escape(&record.args),
        escape(&record.result)
    )
}

/// The end marker's line.
pub fn end() -> String {
    format!("{END}\t\tok\n")
}

/// Whether an output, as far as it has been written, has its end marker:
/// what tells a recorder the run is complete while the host still runs.
pub fn ended(bytes: &[u8]) -> bool {
    lines(bytes).any(|line| line.starts_with(b"#end\t") && line.ends_with(b"\tok"))
}

/// The lines of an output, ended by LF, CR or CRLF.
fn lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .iter()
            .position(|&b| b == b'\n' || b == b'\r')
            .unwrap_or(rest.len());
        let line = &rest[..end];
        let skip = match rest.get(end..) {
            Some([b'\r', b'\n', ..]) => 2,
            Some([_, ..]) => 1,
            _ => 0,
        };
        rest = &rest[end + skip..];
        Some(line)
    })
}

fn field(bytes: &[u8], encoding: Encoding, line: usize) -> Result<String, WireError> {
    let mut out = String::with_capacity(bytes.len());
    let mut bytes = bytes.iter();
    while let Some(&byte) = bytes.next() {
        if byte == b'\\' {
            out.push(match bytes.next() {
                Some(b'\\') => '\\',
                Some(b't') => '\t',
                Some(b'r') => '\r',
                Some(b'n') => '\n',
                _ => return Err(WireError::Escape { line }),
            });
        } else if byte > 0x7F && encoding == Encoding::Ascii {
            return Err(WireError::Encoding { line, byte });
        } else {
            out.push(byte as char);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One case of `vectors/wire.json`: an output, and its records or the
    /// reason it is refused.
    #[derive(Deserialize)]
    struct Vector {
        name: String,
        output: String,
        #[serde(default)]
        encoding: Encoding,
        records: Option<Vec<Record>>,
        error: Option<String>,
    }

    #[test]
    fn the_vectors() {
        let vectors: Vec<Vector> =
            serde_json::from_str(include_str!("../../../vectors/wire.json")).unwrap();
        assert!(vectors.len() >= 12);
        for vector in vectors {
            // A vector's output is text whose characters are the bytes.
            let bytes: Vec<u8> = vector
                .output
                .chars()
                .map(|c| u8::try_from(u32::from(c)).unwrap())
                .collect();
            match (parse(&bytes, vector.encoding), vector.records, vector.error) {
                (Ok(found), Some(records), None) => assert_eq!(found, records, "{}", vector.name),
                (Err(error), None, Some(wanted)) => {
                    let found = format!("{error:?}");
                    assert!(
                        found.starts_with(&wanted),
                        "{}: {found}, not {wanted}",
                        vector.name
                    );
                }
                (found, _, _) => panic!("{}: {found:?}", vector.name),
            }
        }
    }

    #[test]
    fn the_end_marker_is_seen_as_it_is_written() {
        assert!(!ended(b""));
        assert!(!ended(b"a\tb\tc\n#end\t\to"));
        assert!(!ended(b"note\t#end\tok\n"));
        assert!(ended(b"a\tb\tc\r\n#end\t\tok"));
        assert!(ended(end().as_bytes()));
    }

    #[test]
    fn what_is_written_is_read_back() {
        let records = [
            Record::new("lstrlen", "\"a\tb\"", "3"),
            Record::new("path", "C:\\ORACLE", "line one\r\nline two"),
            Record::new("empty", "", ""),
        ];
        let mut output: String = records.iter().map(line).collect();
        output.push_str(&end());
        assert_eq!(parse(output.as_bytes(), Encoding::Ascii).unwrap(), records);
    }
}
