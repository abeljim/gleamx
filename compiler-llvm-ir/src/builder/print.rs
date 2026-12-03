//! Textual IR output: `dump`, `print` and identifier escaping (Builder.zig 10918-12025, 16674-16682).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use std::fmt::Write as _;

impl Builder {
    /// `dump`: prints the module to stderr, ignoring errors. Upstream's `io`
    /// parameter is dropped.
    pub fn dump(&mut self) {
        todo!("port: Builder.zig:10918 dump")
    }

    /// `printToFilePath`: prints the module to the file at `path`, creating it.
    /// Upstream's `io`/`dir` parameters become a path relative to the current
    /// directory.
    pub fn print_to_file_path(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        todo!("port: Builder.zig:10924 printToFilePath")
    }

    /// `printToFile`: prints the module to `file` through a buffered writer.
    pub fn print_to_file(&mut self, file: &mut dyn std::io::Write) -> std::io::Result<()> {
        todo!("port: Builder.zig:10931 printToFile")
    }

    /// `print`: writes the module as textual LLVM IR.
    pub fn print(&mut self, w: &mut dyn std::fmt::Write) -> std::fmt::Result {
        todo!("port: Builder.zig:10937 print")
    }

    /// `isValidIdentifier`: whether `id` can be printed without quotes.
    // zig: Builder.zig:12001 isValidIdentifier
    pub fn is_valid_identifier(id: &[u8]) -> bool {
        for (index, &byte) in id.iter().enumerate() {
            match byte {
                b'$' | b'-' | b'.' | b'A'..=b'Z' | b'_' | b'a'..=b'z' => {}
                b'0'..=b'9' => {
                    if index == 0 {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        true
    }

    /// `printEscapedString`: writes `slice` with `\\` doubled and bytes outside
    /// printable ASCII (and `"`) as `\XX`, quoted per `quotes`.
    // zig: Builder.zig:12011 printEscapedString
    pub fn print_escaped_string(
        slice: &[u8],
        quotes: QuoteBehavior,
        w: &mut dyn std::fmt::Write,
    ) -> std::fmt::Result {
        let need_quotes = match quotes {
            QuoteBehavior::AlwaysQuote => true,
            QuoteBehavior::QuoteUnlessValidIdentifier => !Builder::is_valid_identifier(slice),
        };
        if need_quotes {
            w.write_char('"')?;
        }
        for &byte in slice {
            match byte {
                b'\\' => w.write_str("\\\\")?,
                b' '..=b'!' | b'#'..=b'[' | b']'..=b'~' => w.write_char(byte as char)?,
                _ => write!(w, "\\{byte:02X}")?,
            }
        }
        if need_quotes {
            w.write_char('"')?;
        }
        Ok(())
    }
}

crate::extra_data! {
    /// `NoExtra`: the extra type of items that store no extra data.
    pub(crate) struct NoExtra {}
}

crate::zig_enum! {
    /// `QuoteBehavior`.
    pub enum QuoteBehavior: u8, bits = 1 {
        AlwaysQuote = 0 => "always_quote",
        QuoteUnlessValidIdentifier = 1 => "quote_unless_valid_identifier",
    }
}

/// `FormatFlags`: the `{,}`, `{ }` and `{%}` format specifier options of the
/// IR printer's formatters.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct FormatFlags {
    /// Zig default: `false`.
    pub comma: bool,
    /// Zig default: `false`.
    pub space: bool,
    /// Zig default: `false`.
    pub percent: bool,
}

impl FormatFlags {
    // zig: Builder.zig:16679 onlyPercent
    pub(crate) fn only_percent(self) -> bool {
        !self.comma && !self.space && self.percent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escaped(slice: &[u8], quotes: QuoteBehavior) -> std::string::String {
        let mut out = std::string::String::new();
        Builder::print_escaped_string(slice, quotes, &mut out).unwrap();
        out
    }

    #[test]
    fn valid_identifiers() {
        assert!(Builder::is_valid_identifier(b"foo.bar$-_9"));
        assert!(Builder::is_valid_identifier(b""));
        assert!(!Builder::is_valid_identifier(b"9foo"));
        assert!(!Builder::is_valid_identifier(b"a b"));
    }

    #[test]
    fn escaping_matches_upstream() {
        assert_eq!(
            escaped(b"abc", QuoteBehavior::QuoteUnlessValidIdentifier),
            "abc"
        );
        assert_eq!(escaped(b"abc", QuoteBehavior::AlwaysQuote), "\"abc\"");
        assert_eq!(
            escaped(
                b"a\"b\\c\n\x7f\xff ~",
                QuoteBehavior::QuoteUnlessValidIdentifier
            ),
            "\"a\\22b\\\\c\\0A\\7F\\FF ~\""
        );
        assert_eq!(
            escaped(b"1", QuoteBehavior::QuoteUnlessValidIdentifier),
            "\"1\""
        );
    }

    #[test]
    fn format_flags_only_percent() {
        assert!(
            FormatFlags {
                percent: true,
                ..Default::default()
            }
            .only_percent()
        );
        assert!(
            !FormatFlags {
                percent: true,
                comma: true,
                ..Default::default()
            }
            .only_percent()
        );
        assert!(!FormatFlags::default().only_percent());
    }
}
