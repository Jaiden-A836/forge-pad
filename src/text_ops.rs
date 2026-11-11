//! Pure operations on the line buffer. Ranges are half-open: `start` is included and `end`
//! is the position just after the last selected character.

use edtui::{Index2, Lines, RowIndex};

/// Normalize text from the system clipboard or bracketed paste.
///
/// Keeps `\n` and `\t`, maps `\r\n` / `\r` / Unicode line separators to `\n`,
/// strips a leading BOM, and drops other control characters that break layout.
pub fn normalize_paste(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    if chars.peek() == Some(&'\u{FEFF}') {
        chars.next();
    }
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            }
            '\n' | '\t' => out.push(ch),
            '\u{2028}' | '\u{2029}' => out.push('\n'),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

pub fn from_str(text: &str) -> Lines {
    Lines::new(
        text.split('\n')
            .map(|l| l.chars().collect::<Vec<char>>())
            .collect::<Vec<_>>(),
    )
}

pub fn row(lines: &Lines, row: usize) -> &[char] {
    lines.get(RowIndex::new(row)).map_or(&[][..], Vec::as_slice)
}

pub fn row_len(lines: &Lines, row_index: usize) -> usize {
    row(lines, row_index).len()
}

pub fn last_row(lines: &Lines) -> usize {
    lines.len().saturating_sub(1)
}

pub fn end_of_text(lines: &Lines) -> Index2 {
    let r = last_row(lines);
    Index2::new(r, row_len(lines, r))
}

/// Pulls a position back inside the text.
pub fn clamp(lines: &Lines, pos: Index2) -> Index2 {
    let r = pos.row.min(last_row(lines));
    Index2::new(r, pos.col.min(row_len(lines, r)))
}

pub fn to_string(lines: &Lines) -> String {
    let mut out = String::new();
    for r in 0..lines.len() {
        if r > 0 {
            out.push('\n');
        }
        out.extend(row(lines, r));
    }
    out
}

pub fn slice(lines: &Lines, start: Index2, end: Index2) -> String {
    let mut out = String::new();
    for r in start.row..=end.row.min(last_row(lines)) {
        let chars = row(lines, r);
        let from = if r == start.row {
            start.col.min(chars.len())
        } else {
            0
        };
        let to = if r == end.row {
            end.col.min(chars.len())
        } else {
            chars.len()
        };
        if r > start.row {
            out.push('\n');
        }
        out.extend(&chars[from..to.max(from)]);
    }
    out
}

pub fn delete(lines: &mut Lines, start: Index2, end: Index2) {
    if start >= end {
        return;
    }
    let tail: Vec<char> = row(lines, end.row)[end.col.min(row_len(lines, end.row))..].to_vec();
    for _ in start.row + 1..=end.row {
        lines.remove(RowIndex::new(start.row + 1));
    }
    if let Some(first) = lines.get_mut(RowIndex::new(start.row)) {
        first.truncate(start.col);
        first.extend(tail);
    }
}

/// Inserts `text` (which may contain `\n`) and returns the position after it.
pub fn insert(lines: &mut Lines, at: Index2, text: &str) -> Index2 {
    let at = clamp(lines, at);
    let mut parts = text.split('\n');
    let first: Vec<char> = parts.next().unwrap_or("").chars().collect();
    let rest: Vec<Vec<char>> = parts.map(|p| p.chars().collect()).collect();
    let Some(line) = lines.get_mut(RowIndex::new(at.row)) else {
        return at;
    };
    if rest.is_empty() {
        let n = first.len();
        line.splice(at.col..at.col, first);
        return Index2::new(at.row, at.col + n);
    }
    let tail = line.split_off(at.col);
    line.extend(first);
    let last = rest.len() - 1;
    let end_col = rest[last].len();
    for (i, mut r) in rest.into_iter().enumerate() {
        if i == last {
            r.extend(tail.iter().copied());
        }
        lines.insert(RowIndex::new(at.row + 1 + i), r);
    }
    Index2::new(at.row + 1 + last, end_col)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(r: usize, c: usize) -> Index2 {
        Index2::new(r, c)
    }

    #[test]
    fn text_roundtrip_keeps_empty_lines() {
        for s in ["", "a", "a\n", "\n\nx", "héllo\n日本"] {
            assert_eq!(to_string(&from_str(s)), s);
        }
    }

    #[test]
    fn slice_and_delete_across_lines() {
        let mut l = from_str("hello\nbig\nworld");
        assert_eq!(slice(&l, p(0, 3), p(2, 2)), "lo\nbig\nwo");
        delete(&mut l, p(0, 3), p(2, 2));
        assert_eq!(to_string(&l), "helrld");
    }

    #[test]
    fn delete_within_line_and_newline() {
        let mut l = from_str("abc\ndef");
        delete(&mut l, p(0, 1), p(0, 2));
        assert_eq!(to_string(&l), "ac\ndef");
        delete(&mut l, p(0, 2), p(1, 0));
        assert_eq!(to_string(&l), "acdef");
    }

    #[test]
    fn insert_single_and_multi_line() {
        let mut l = from_str("ab");
        assert_eq!(insert(&mut l, p(0, 1), "XY"), p(0, 3));
        assert_eq!(to_string(&l), "aXYb");
        assert_eq!(insert(&mut l, p(0, 2), "1\n2\n3"), p(2, 1));
        assert_eq!(to_string(&l), "aX1\n2\n3Yb");
    }

    #[test]
    fn unicode_columns_are_chars() {
        let mut l = from_str("日本語");
        delete(&mut l, p(0, 1), p(0, 2));
        assert_eq!(to_string(&l), "日語");
    }

    #[test]
    fn normalize_paste_keeps_tabs_and_strips_controls() {
        assert_eq!(
            normalize_paste("\u{FEFF}a\r\nb\rc\u{2028}d\t\u{0000}e"),
            "a\nb\nc\nd\te"
        );
    }
}
