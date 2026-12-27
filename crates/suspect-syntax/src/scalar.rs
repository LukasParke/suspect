//! Quoted and block scalar decoding shared by the CST and fast readers.

use std::borrow::Cow;

use crate::{Format, ScalarStyle};

/// Decodes the content of a YAML 1.2 `|` (literal) or `>` (folded) block scalar.
///
/// `header` is the indicator line from `|` or `>` on, `lines` the raw content
/// lines without their line breaks, and `owner_indent` the column of the
/// mapping key or `-` that owns the scalar, which an explicit indentation
/// indicator (`|2`) counts from.
///
/// Returns `None` when the header is not a valid block scalar header.
#[must_use]
pub fn decode_block_scalar<'l>(
    header: &[u8],
    lines: impl IntoIterator<Item = &'l [u8]>,
    owner_indent: usize,
) -> Option<Vec<u8>> {
    let folded = match header.first()? {
        b'|' => false,
        b'>' => true,
        _ => return None,
    };
    let mut chomp = None;
    let mut explicit_indent = None;
    for (index, &byte) in header.iter().enumerate().skip(1) {
        match byte {
            b'-' | b'+' if chomp.is_none() => chomp = Some(byte),
            b'1'..=b'9' if explicit_indent.is_none() => {
                explicit_indent = Some(owner_indent + usize::from(byte - b'0'));
            }
            b' ' | b'\t' | b'\r' | b'\n' => {
                // Only a comment, separated by whitespace, may follow.
                let rest = header[index..].trim_ascii();
                if !rest.is_empty() && rest[0] != b'#' {
                    return None;
                }
                break;
            }
            _ => return None,
        }
    }

    let lines: Vec<&[u8]> = lines
        .into_iter()
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .collect();
    let leading_spaces = |line: &[u8]| line.iter().take_while(|&&byte| byte == b' ').count();
    let indent = explicit_indent.unwrap_or_else(|| {
        lines
            .iter()
            .find(|line| leading_spaces(line) < line.len())
            .map_or(usize::MAX, |line| leading_spaces(line))
    });

    let mut out = Vec::with_capacity(lines.iter().map(|line| line.len() + 1).sum());
    // Line breaks seen since the last content line, not yet written.
    let mut empty_lines = 0_usize;
    // Whether the last content line starts with whitespace; `None` before any.
    let mut previous_spaced = None;
    for line in lines {
        // A line no longer than the indentation holds no content.
        let content = line.get(leading_spaces(line).min(indent)..).unwrap_or(b"");
        if content.is_empty() {
            empty_lines += 1;
            continue;
        }
        let spaced = matches!(content[0], b' ' | b'\t');
        let breaks = match previous_spaced {
            None => empty_lines,
            // Folding drops the break between two plain text lines. Text that
            // is indented further keeps every break around it.
            Some(false) if folded && !spaced => {
                if empty_lines == 0 {
                    out.push(b' ');
                }
                empty_lines
            }
            Some(_) => empty_lines + 1,
        };
        out.extend(std::iter::repeat_n(b'\n', breaks));
        out.extend_from_slice(content);
        empty_lines = 0;
        previous_spaced = Some(spaced);
    }
    let has_content = previous_spaced.is_some();
    let trailing = match chomp {
        Some(b'-') => 0,
        Some(_) => empty_lines + usize::from(has_content),
        None => usize::from(has_content),
    };
    out.extend(std::iter::repeat_n(b'\n', trailing));
    Some(out)
}

/// Decodes a complete quoted JSON or YAML scalar, including its outer quotes.
///
/// Invalid UTF-8, malformed escapes, unpaired surrogates and invalid Unicode
/// scalar values return `None`; callers must not silently repair them. YAML
/// single quotes, extended double-quote escapes and flow-line folding follow
/// YAML 1.2. JSON accepts only its own escape forms and rejects raw controls.
#[must_use]
pub fn decode_quoted_scalar(
    text: &[u8],
    style: ScalarStyle,
    format: Format,
) -> Option<Cow<'_, [u8]>> {
    std::str::from_utf8(text).ok()?;
    let quote = match style {
        ScalarStyle::DoubleQuoted => b'"',
        ScalarStyle::SingleQuoted if format == Format::Yaml => b'\'',
        _ => return None,
    };
    if text.len() < 2 || text.first() != Some(&quote) || text.last() != Some(&quote) {
        return None;
    }
    let inner = &text[1..text.len() - 1];
    if !inner.iter().any(|&b| {
        b == quote || (quote == b'"' && b == b'\\') || b < 0x20 || b == b'\r' || b == b'\n'
    }) {
        return Some(Cow::Borrowed(inner));
    }
    let mut out = Vec::with_capacity(inner.len());
    let mut i = 0;
    while i < inner.len() {
        let byte = inner[i];
        if byte == quote {
            if quote != b'\'' || inner.get(i + 1) != Some(&quote) {
                return None;
            }
            out.push(quote);
            i += 2;
        } else if quote == b'"' && byte == b'\\' {
            i += 1;
            let escaped = *inner.get(i)?;
            i += 1;
            if format == Format::Yaml && matches!(escaped, b'\n' | b'\r') {
                // Escaped line breaks contribute no space. Subsequent empty
                // lines still contribute their line breaks.
                skip_line_break(inner, &mut i, escaped);
                skip_indent(inner, &mut i);
                while inner.get(i).is_some_and(|b| matches!(b, b'\n' | b'\r')) {
                    let line_break = inner[i];
                    i += 1;
                    skip_line_break(inner, &mut i, line_break);
                    skip_indent(inner, &mut i);
                    out.push(b'\n');
                }
                continue;
            }
            let value = match escaped {
                b'"' => '"',
                b'\\' => '\\',
                b'/' => '/',
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'0' if format == Format::Yaml => '\0',
                b'a' if format == Format::Yaml => '\u{7}',
                b'v' if format == Format::Yaml => '\u{b}',
                b'e' if format == Format::Yaml => '\u{1b}',
                b' ' if format == Format::Yaml => ' ',
                b'\t' if format == Format::Yaml => '\t',
                b'N' if format == Format::Yaml => '\u{85}',
                b'_' if format == Format::Yaml => '\u{a0}',
                b'L' if format == Format::Yaml => '\u{2028}',
                b'P' if format == Format::Yaml => '\u{2029}',
                b'u' | b'U' | b'x' => {
                    let width = match escaped {
                        b'u' => 4,
                        b'U' if format == Format::Yaml => 8,
                        b'x' if format == Format::Yaml => 2,
                        _ => return None,
                    };
                    let mut codepoint = hex_digits(inner, &mut i, width)?;
                    if (0xd800..=0xdbff).contains(&codepoint) && escaped == b'u' {
                        if inner.get(i..i + 2)? != b"\\u" {
                            return None;
                        }
                        i += 2;
                        let low = hex_digits(inner, &mut i, 4)?;
                        if !(0xdc00..=0xdfff).contains(&low) {
                            return None;
                        }
                        codepoint = 0x10000 + ((codepoint - 0xd800) << 10) + (low - 0xdc00);
                    }
                    char::from_u32(codepoint)?
                }
                _ => return None,
            };
            let mut encoded = [0u8; 4];
            out.extend_from_slice(value.encode_utf8(&mut encoded).as_bytes());
        } else if format == Format::Yaml && matches!(byte, b'\n' | b'\r') {
            while out.last().is_some_and(|b| matches!(b, b' ' | b'\t')) {
                out.pop();
            }
            let mut breaks = 0;
            while inner.get(i).is_some_and(|b| matches!(b, b'\n' | b'\r')) {
                let line_break = inner[i];
                i += 1;
                skip_line_break(inner, &mut i, line_break);
                skip_indent(inner, &mut i);
                breaks += 1;
            }
            if breaks == 1 {
                out.push(b' ');
            } else {
                out.extend(std::iter::repeat_n(b'\n', breaks - 1));
            }
        } else {
            if byte < 0x20 && (format == Format::Json || byte != b'\t') {
                return None;
            }
            out.push(byte);
            i += 1;
        }
    }
    Some(Cow::Owned(out))
}

fn hex_digits(bytes: &[u8], offset: &mut usize, width: usize) -> Option<u32> {
    let digits = bytes.get(*offset..*offset + width)?;
    let mut value = 0;
    for &digit in digits {
        value = value * 16 + char::from(digit).to_digit(16)?;
    }
    *offset += width;
    Some(value)
}

fn skip_line_break(bytes: &[u8], offset: &mut usize, first: u8) {
    if first == b'\r' && bytes.get(*offset) == Some(&b'\n') {
        *offset += 1;
    }
}

fn skip_indent(bytes: &[u8], offset: &mut usize) {
    while bytes
        .get(*offset)
        .is_some_and(|b| matches!(b, b' ' | b'\t'))
    {
        *offset += 1;
    }
}

#[cfg(test)]
mod block_tests {
    use super::decode_block_scalar;

    /// Every expectation is what PyYAML reads for the same text.
    #[test]
    fn block_scalars_follow_yaml_1_2() {
        let cases: &[(&str, &[&str], &str)] = &[
            ("|", &["  a", "", "  b"], "a\n\nb\n"),
            ("|-", &["  a", "  b"], "a\nb"),
            ("|+", &["  a", "", ""], "a\n\n\n"),
            (">", &["  a", "  b"], "a b\n"),
            (">-", &["  a", "  b", "", "  c"], "a b\nc"),
            (">", &["  a", "", "", "  b"], "a\n\nb\n"),
            (">", &["  a", "   more", "  b"], "a\n more\nb\n"),
            (">", &["  a", "", "   more", "", "  b"], "a\n\n more\n\nb\n"),
            ("|", &["", "  a"], "\na\n"),
            (">", &["", "", "  a"], "\n\na\n"),
            ("|2", &["   lead", "  b"], " lead\nb\n"),
            (">2-", &["   lead", "  b"], " lead\nb"),
            ("|+", &["", ""], "\n\n"),
            ("|", &["", ""], ""),
            (">+", &["  a", "  b", "", ""], "a b\n\n\n"),
            ("|- # note", &["  a"], "a"),
        ];
        for (header, lines, expected) in cases {
            let decoded = decode_block_scalar(
                header.as_bytes(),
                lines.iter().map(|line| line.as_bytes()),
                0,
            )
            .expect("valid header");
            assert_eq!(
                String::from_utf8(decoded).unwrap(),
                *expected,
                "{header} {lines:?}"
            );
        }
    }

    #[test]
    fn explicit_indentation_counts_from_the_owner() {
        let decoded = decode_block_scalar(b"|2", [b"      a".as_slice()], 2).unwrap();
        assert_eq!(decoded, b"  a\n");
    }

    #[test]
    fn malformed_headers_are_refused() {
        for header in ["", "a", "|x", "|--", "|22", "|0", "| text"] {
            assert_eq!(
                decode_block_scalar(header.as_bytes(), [], 0),
                None,
                "{header}"
            );
        }
    }
}
