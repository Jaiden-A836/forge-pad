//! Plain-text search over the line buffer.

use edtui::{Index2, Lines};

use crate::text_ops::{last_row, row};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub start: Index2,
    pub len: usize,
}

impl Match {
    pub fn end(&self) -> Index2 {
        Index2::new(self.start.row, self.start.col + self.len)
    }
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn matches_at(hay: &[char], at: usize, needle: &[char], case_sensitive: bool) -> bool {
    if at + needle.len() > hay.len() {
        return false;
    }
    hay[at..at + needle.len()]
        .iter()
        .zip(needle)
        .all(|(&a, &b)| if case_sensitive { a == b } else { fold(a) == b })
}

fn needle_chars(query: &str, case_sensitive: bool) -> Vec<char> {
    if case_sensitive {
        query.chars().collect()
    } else {
        query.chars().map(fold).collect()
    }
}

/// Every match in one row, left to right, non-overlapping.
fn row_matches(line: &[char], needle: &[char], case_sensitive: bool) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= line.len() {
        if matches_at(line, i, needle, case_sensitive) {
            out.push(i);
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

/// All matches in the document, up to `limit`.
pub fn find_all(lines: &Lines, query: &str, case_sensitive: bool, limit: usize) -> Vec<Match> {
    let needle = needle_chars(query, case_sensitive);
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    for r in 0..lines.len() {
        for c in row_matches(row(lines, r), &needle, case_sensitive) {
            out.push(Match {
                start: Index2::new(r, c),
                len: needle.len(),
            });
            if out.len() >= limit {
                return out;
            }
        }
    }
    out
}

/// The next match at or after `from` (forward) or the last match strictly before `from`
/// (backward), wrapping around the document.
pub fn find_from(
    lines: &Lines,
    query: &str,
    from: Index2,
    forward: bool,
    case_sensitive: bool,
) -> Option<Match> {
    let needle = needle_chars(query, case_sensitive);
    if needle.is_empty() {
        return None;
    }
    let rows = last_row(lines) + 1;
    let mk = |r: usize, c: usize| Match {
        start: Index2::new(r, c),
        len: needle.len(),
    };
    if forward {
        for step in 0..=rows {
            let r = (from.row + step) % rows;
            let found = row_matches(row(lines, r), &needle, case_sensitive);
            let hit = if step == 0 {
                found.into_iter().find(|&c| c >= from.col)
            } else if step == rows {
                found.into_iter().find(|&c| c < from.col)
            } else {
                found.into_iter().next()
            };
            if let Some(c) = hit {
                return Some(mk(r, c));
            }
        }
    } else {
        for step in 0..=rows {
            let r = (from.row + rows - step % rows) % rows;
            let found = row_matches(row(lines, r), &needle, case_sensitive);
            let hit = if step == 0 {
                found.into_iter().rev().find(|&c| c < from.col)
            } else if step == rows {
                found.into_iter().rev().find(|&c| c >= from.col)
            } else {
                found.into_iter().next_back()
            };
            if let Some(c) = hit {
                return Some(mk(r, c));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_ops::from_str;

    fn p(r: usize, c: usize) -> Index2 {
        Index2::new(r, c)
    }

    #[test]
    fn finds_forward_with_wraparound() {
        let l = from_str("foo bar\nbaz foo");
        assert_eq!(
            find_from(&l, "foo", p(0, 0), true, true).unwrap().start,
            p(0, 0)
        );
        assert_eq!(
            find_from(&l, "foo", p(0, 1), true, true).unwrap().start,
            p(1, 4)
        );
        assert_eq!(
            find_from(&l, "foo", p(1, 5), true, true).unwrap().start,
            p(0, 0)
        );
    }

    #[test]
    fn finds_backward_with_wraparound() {
        let l = from_str("foo bar\nbaz foo");
        assert_eq!(
            find_from(&l, "foo", p(1, 4), false, true).unwrap().start,
            p(0, 0)
        );
        assert_eq!(
            find_from(&l, "foo", p(0, 0), false, true).unwrap().start,
            p(1, 4)
        );
    }

    #[test]
    fn case_insensitive_and_unicode() {
        let l = from_str("Straße ÉCOLE");
        assert!(find_from(&l, "école", p(0, 0), true, false).is_some());
        assert!(find_from(&l, "école", p(0, 0), true, true).is_none());
        assert_eq!(find_all(&l, "e", false, 10).len(), 2);
    }

    #[test]
    fn empty_and_missing_queries_find_nothing() {
        let l = from_str("abc");
        assert!(find_from(&l, "", p(0, 0), true, true).is_none());
        assert!(find_from(&l, "zzz", p(0, 0), true, true).is_none());
        assert_eq!(find_all(&l, "b", true, 5).len(), 1);
    }
}
