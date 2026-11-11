//! Live markdown highlighting for the editor, expressed as edtui `Highlight` ranges.
//!
//! edtui applies the *first* matching range to a cell, so inner elements (code, tags, emphasis)
//! are pushed before line-level styles (headings, quotes, done tasks).

use edtui::{Highlight, Index2, Lines};
use ratatui::style::{Modifier, Style};

use crate::theme::{accent, background, border, err, muted, ok, rust, surface_raised, warn};

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

/// Styles for one highlight mode; `highlights` never builds a `Style` itself.
#[derive(Clone, Copy)]
pub struct Scheme {
    pub h1: Style,
    pub h2: Style,
    pub h3: Style,
    pub code: Style,
    pub link: Style,
    pub tag: Style,
    pub quote: Style,
    pub task: Style,
    pub dim: Style,
    /// List markers (`- `, `1. `) and checkboxes — always kept visible in live preview.
    pub list: Style,
    /// Table pipe / rule chrome.
    pub table: Style,
    /// Markdown chrome hidden on inactive live-preview lines.
    pub conceal: Style,
    /// `==highlight==` marker.
    pub mark: Style,
    /// `~~struck~~` text.
    pub strike: Style,
    /// `%%comment%%` text.
    pub comment: Style,
    colored: bool,
}

impl Scheme {
    /// Invisible chrome via background-matching foreground.
    ///
    /// Avoids `Modifier::HIDDEN` (SGR 8): support varies by terminal, and hiding list
    /// markers that way leaves confusing gaps and breaks editing cues.
    fn conceal_style() -> Style {
        Style::new().fg(background())
    }

    pub fn mono() -> Scheme {
        let dim = Style::new().fg(muted());
        let bold = Style::new().add_modifier(Modifier::BOLD);
        Scheme {
            h1: bold,
            h2: bold,
            h3: bold,
            code: dim,
            link: Style::new().add_modifier(Modifier::UNDERLINED),
            tag: dim,
            quote: Style::new().add_modifier(Modifier::ITALIC),
            task: dim,
            dim,
            list: dim,
            table: dim,
            conceal: Self::conceal_style(),
            mark: Style::new().add_modifier(Modifier::REVERSED),
            strike: Style::new().add_modifier(Modifier::CROSSED_OUT),
            comment: dim.add_modifier(Modifier::ITALIC),
            colored: false,
        }
    }

    pub fn color() -> Scheme {
        let dim = Style::new().fg(muted());
        let accent_s = Style::new().fg(accent());
        Scheme {
            h1: accent_s.add_modifier(Modifier::BOLD),
            h2: Style::new().fg(warn()),
            h3: Style::new().fg(rust()),
            code: Style::new().fg(accent()).bg(surface_raised()),
            link: accent_s.add_modifier(Modifier::UNDERLINED),
            tag: Style::new().fg(warn()),
            quote: dim.add_modifier(Modifier::ITALIC),
            task: accent_s,
            dim,
            list: Style::new().fg(rust()),
            table: Style::new().fg(border()),
            conceal: Self::conceal_style(),
            mark: Style::new().fg(background()).bg(warn()),
            strike: dim.add_modifier(Modifier::CROSSED_OUT),
            comment: dim.add_modifier(Modifier::ITALIC),
            colored: true,
        }
    }

    /// Theme-aware scheme for the current terminal color mode.
    pub fn active() -> Scheme {
        if crate::theme::mode() == crate::theme::ColorMode::NoColor {
            Scheme::mono()
        } else {
            Scheme::color()
        }
    }

    /// Obsidian-style live preview: hide chrome on lines that are not focused.
    /// List markers and table structure stay visible so lists/tables remain readable.
    fn for_live_line(self, focused: bool) -> Scheme {
        if focused {
            self
        } else {
            Scheme {
                dim: self.conceal,
                comment: self.conceal,
                ..self
            }
        }
    }
}

/// Checkbox / text offsets for a list line: `  - [x] text`.
struct ListLine {
    /// Column where the item text starts (after marker and checkbox).
    text_start: usize,
    /// Column of `[` when the item has a checkbox.
    checkbox: Option<usize>,
    done: bool,
}

/// Parse a list item line; `None` when the line is not a list item.
fn list_line(line: &[char]) -> Option<ListLine> {
    let indent = line.iter().take_while(|c| **c == ' ').count();
    let rest = &line[indent..];
    let marker_len = match rest {
        ['-' | '*' | '+', ' ', ..] => 2,
        _ => {
            let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 && rest.get(digits) == Some(&'.') && rest.get(digits + 1) == Some(&' ') {
                digits + 2
            } else {
                return None;
            }
        }
    };
    let after = &rest[marker_len..];
    let (checkbox, done, text_start) = match after {
        ['[', m, ']', ' ', ..] | ['[', m, ']'] if matches!(m, ' ' | 'x' | 'X') => (
            Some(indent + marker_len),
            *m != ' ',
            indent + marker_len + 4.min(after.len()),
        ),
        _ => (None, false, indent + marker_len),
    };
    Some(ListLine {
        text_start,
        checkbox,
        done,
    })
}

/// `[[target]]` opening at `i`: the closing `]]` index `j` and the trimmed inner range
/// `(start, end_inclusive)` for a well-formed `[[target]]`.
fn wikilink(line: &[char], i: usize) -> Option<(usize, usize, usize)> {
    if line.get(i) != Some(&'[') || line.get(i + 1) != Some(&'[') {
        return None;
    }
    let j =
        (i + 2..line.len().saturating_sub(1)).find(|&j| line[j] == ']' && line[j + 1] == ']')?;
    if line[i + 2..j].iter().any(|&c| c == '[' || c == ']') {
        return None;
    }
    let start = (i + 2..j).find(|&k| !line[k].is_whitespace())?;
    let end = (i + 2..j).rev().find(|&k| !line[k].is_whitespace())?;
    Some((j, start, end))
}

struct Sink<'a> {
    row: usize,
    out: &'a mut Vec<Highlight>,
}

impl Sink<'_> {
    fn push(&mut self, start: usize, end_inclusive: usize, style: Style) {
        if end_inclusive >= start {
            self.out.push(Highlight::new(
                Index2::new(self.row, start),
                Index2::new(self.row, end_inclusive),
                style,
            ));
        }
    }
}

fn is_word(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric())
}

/// Index of the first character of a two-character closer (`==`, `~~`, `%%`).
fn closer(line: &[char], from: usize, until: usize, ch: char) -> Option<usize> {
    let mut i = from;
    while i + 1 < until {
        if line[i] == ch && line[i + 1] == ch {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Inline elements: code spans, links, bold/italic, tags, highlights, strike, comments.
fn inline(line: &[char], from: usize, until: usize, s: &mut Sink, sc: &Scheme) {
    let dim_s = sc.dim;
    let n = until.min(line.len());
    let mut i = from;
    while i < n {
        let c = line[i];
        match c {
            '`' => {
                if let Some(j) = (i + 1..n).find(|&j| line[j] == '`') {
                    s.push(i, i, dim_s);
                    if j > i + 1 {
                        s.push(i + 1, j - 1, sc.code);
                    }
                    s.push(j, j, dim_s);
                    i = j + 1;
                    continue;
                }
            }
            '=' | '~' | '%' => {
                let mate = line.get(i + 1) == Some(&c);
                let doubled = line.get(i.wrapping_sub(1)) == Some(&c);
                if mate
                    && !doubled
                    && let Some(j) = closer(line, i + 2, n, c)
                {
                    if j > i + 2 {
                        let style = match c {
                            '=' => sc.mark,
                            '~' => sc.strike,
                            _ => sc.comment,
                        };
                        s.push(i, i + 1, dim_s);
                        s.push(j, j + 1, dim_s);
                        s.push(i + 2, j - 1, style);
                    }
                    i = j + 2;
                    continue;
                }
            }
            '[' => {
                // [[wikilink]]. Text after `|` is the alias Obsidian shows.
                if let Some((j, start, end)) = wikilink(line, i) {
                    s.push(i, i + 1, dim_s);
                    if let Some(bar) = line[start..=end].iter().position(|&ch| ch == '|') {
                        let bar = start + bar;
                        s.push(start, bar, dim_s);
                        if bar < end {
                            s.push(bar + 1, end, sc.link);
                        }
                    } else {
                        s.push(start, end, sc.link);
                    }
                    s.push(j, j + 1, dim_s);
                    i = j + 2;
                    continue;
                }
                // [text](url)
                if let Some(close) = (i + 1..n).find(|&j| line[j] == ']')
                    && line.get(close + 1) == Some(&'(')
                    && let Some(end) = (close + 2..n).find(|&j| line[j] == ')')
                {
                    s.push(i, i, dim_s);
                    s.push(i + 1, close - 1, sc.link);
                    s.push(close, end, dim_s);
                    i = end + 1;
                    continue;
                }
            }
            '*' | '_' => {
                let double = line.get(i + 1) == Some(&c);
                let len = if double { 2 } else { 1 };
                let opens = !is_word(line.get(i.wrapping_sub(1))) && is_word(line.get(i + len));
                if opens {
                    let mut j = i + len;
                    let mut found = None;
                    while j + len <= n {
                        if line[j..j + len].iter().all(|&x| x == c) && is_word(line.get(j - 1)) {
                            found = Some(j);
                            break;
                        }
                        j += 1;
                    }
                    if let Some(j) = found {
                        let style = if double {
                            Style::new().add_modifier(Modifier::BOLD)
                        } else {
                            Style::new().add_modifier(Modifier::ITALIC)
                        };
                        s.push(i, i + len - 1, dim_s);
                        s.push(i + len, j - 1, style);
                        s.push(j, j + len - 1, dim_s);
                        i = j + len;
                        continue;
                    }
                }
            }
            '#' => {
                let at_boundary = i == 0 || line[i - 1].is_whitespace();
                let body = line[i + 1..]
                    .iter()
                    .take_while(|c| is_tag_char(**c))
                    .count();
                if at_boundary
                    && body > 0
                    && !line[i + 1..i + 1 + body].iter().all(|c| c.is_ascii_digit())
                {
                    s.push(i, i + body, sc.tag);
                    i += body + 1;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
}

struct CalloutLine {
    bracket: usize,
    /// Inclusive end of `[!type]` and a trailing `+` or `-` fold marker.
    chrome_end: usize,
    name: String,
    title: usize,
}

/// `> [!type] title`, with the fold marker either inside (`[!type-]`) or just after (`[!type]-`).
fn callout_line(line: &[char], indent: usize) -> Option<CalloutLine> {
    let mut i = indent + 1;
    if line.get(i) == Some(&' ') {
        i += 1;
    }
    if line.get(i) != Some(&'[') || line.get(i + 1) != Some(&'!') {
        return None;
    }
    let name_at = i + 2;
    let close = (name_at..line.len()).find(|&k| line[k] == ']')?;
    let mut name: String = line[name_at..close].iter().collect();
    if name.len() > 1 && (name.ends_with('+') || name.ends_with('-')) {
        name.pop();
    }
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let mut chrome_end = close;
    if matches!(line.get(close + 1), Some('+' | '-')) {
        chrome_end = close + 1;
    }
    let mut title = chrome_end + 1;
    if line.get(title) == Some(&' ') {
        title += 1;
    }
    Some(CalloutLine {
        bracket: i,
        chrome_end,
        name,
        title,
    })
}

fn callout_style(name: &str, colored: bool) -> (Style, Style) {
    if !colored {
        return (
            Style::new().add_modifier(Modifier::BOLD),
            Style::new().fg(muted()).add_modifier(Modifier::ITALIC),
        );
    }
    let fg = match name.to_ascii_lowercase().as_str() {
        "success" | "check" | "done" | "tip" | "hint" => ok(),
        "important" | "example" => accent(),
        "question" | "help" | "faq" | "warning" | "caution" | "attention" => warn(),
        "failure" | "fail" | "missing" | "danger" | "error" | "bug" => err(),
        "quote" | "cite" => muted(),
        _ => muted(),
    };
    (
        Style::new().fg(fg).add_modifier(Modifier::BOLD),
        Style::new().fg(fg),
    )
}

fn line_starts_with(line: &[char], prefix: &str) -> bool {
    line.iter()
        .skip_while(|c| c.is_whitespace())
        .copied()
        .take(prefix.chars().count())
        .eq(prefix.chars())
}

/// GFM table row or separator (`| a | b |`, `|---|---|`, `---|---`).
fn table_line(line: &[char]) -> bool {
    let start = line.iter().take_while(|c| c.is_whitespace()).count();
    let rest = &line[start..];
    if rest.is_empty() {
        return false;
    }
    let pipes = rest.iter().filter(|&&c| c == '|').count();
    if rest[0] == '|' {
        return pipes >= 2;
    }
    pipes >= 1 && rest.contains(&'-') && rest.iter().all(|&c| matches!(c, '-' | ':' | '|' | ' '))
}

fn style_table_line(line: &[char], s: &mut Sink<'_>, sc: &Scheme) {
    let n = line.len();
    if n == 0 {
        return;
    }
    let sep = line.iter().all(|&c| matches!(c, '-' | ':' | '|' | ' '));
    if sep {
        s.push(0, n - 1, sc.table);
        return;
    }
    let mut i = 0;
    while i < n {
        if line[i] == '|' {
            s.push(i, i, sc.table);
            i += 1;
            continue;
        }
        let start = i;
        while i < n && line[i] != '|' {
            i += 1;
        }
        if i > start {
            inline(line, start, i, s, sc);
        }
    }
}

/// Compute highlights for the whole buffer.
///
/// When `focus_row` is `Some`, Obsidian-style live preview hides markdown chrome on every
/// line except that row (the line under the cursor stays fully editable source).
pub fn highlights(lines: &Lines, sc: &Scheme, focus_row: Option<usize>) -> Vec<Highlight> {
    let mut out = Vec::new();
    let mut in_fence = false;
    let mut callout: Option<Style> = None;
    for (row, line) in lines.iter_row().enumerate() {
        let line: &[char] = line;
        let n = line.len();
        if n == 0 {
            callout = None;
            continue;
        }
        let focused = focus_row.is_none_or(|r| r == row);
        let sc = sc.for_live_line(focused);
        let dim_s = sc.dim;
        let mut s = Sink { row, out: &mut out };
        if line_starts_with(line, "```") || line_starts_with(line, "~~~") {
            s.push(0, n - 1, dim_s);
            in_fence = !in_fence;
            callout = None;
            continue;
        }
        if in_fence {
            s.push(0, n - 1, sc.code);
            continue;
        }
        // Headings: `#`s dim/hidden, text by level. Only explicit `#` headings — never
        // auto-style the first line as a title.
        let hashes = line.iter().take_while(|c| **c == '#').count();
        if (1..=6).contains(&hashes) && line.get(hashes) == Some(&' ') {
            s.push(0, hashes, dim_s);
            inline(line, hashes + 1, line.len(), &mut s, &sc);
            let style = match hashes {
                1 => sc.h1,
                2 => sc.h2,
                _ => sc.h3,
            };
            s.push(hashes + 1, n - 1, style);
            continue;
        }
        // Horizontal rule (not a table separator).
        if n >= 3
            && !table_line(line)
            && (line.iter().all(|&c| c == '-') || line.iter().all(|&c| c == '*'))
        {
            s.push(0, n - 1, dim_s);
            continue;
        }
        // Blockquote. `> [!type] title` is an Obsidian callout; following `>` lines keep its color.
        let indent = line.iter().take_while(|c| **c == ' ').count();
        if line.get(indent) == Some(&'>') {
            if let Some(head) = callout_line(line, indent) {
                let (title_style, body) = callout_style(&head.name, sc.colored);
                callout = Some(body);
                s.push(indent, indent, title_style);
                if head.title < n {
                    s.push(head.bracket, head.chrome_end, dim_s);
                    inline(line, head.title, n, &mut s, &sc);
                    s.push(head.title, n - 1, title_style);
                } else {
                    s.push(head.bracket, n - 1, title_style);
                }
                continue;
            }
            if let Some(body) = callout {
                s.push(indent, indent, body.add_modifier(Modifier::BOLD));
                inline(line, indent + 1, n, &mut s, &sc);
                if indent + 1 < n {
                    s.push(indent + 1, n - 1, body);
                }
                continue;
            }
            s.push(indent, indent, dim_s);
            inline(line, indent + 1, n, &mut s, &sc);
            if indent + 1 < n {
                s.push(indent + 1, n - 1, sc.quote);
            }
            continue;
        }
        callout = None;
        // Tables keep pipes visible; soft-wrap is disabled via `nowrap_rows`.
        if table_line(line) {
            style_table_line(line, &mut s, &sc);
            continue;
        }
        // List item: markers stay visible (`list`); open checkbox `task`; done items muted.
        if let Some(item) = list_line(line) {
            if item.done {
                s.push(0, n - 1, sc.list.add_modifier(Modifier::CROSSED_OUT));
                continue;
            }
            match item.checkbox {
                Some(b) => {
                    s.push(indent, b.saturating_sub(1), sc.list);
                    s.push(b, b + 2, sc.task);
                }
                None => s.push(indent, item.text_start.saturating_sub(1), sc.list),
            }
            inline(line, item.text_start, n, &mut s, &sc);
            continue;
        }
        inline(line, 0, n, &mut s, &sc);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn list_line_parses_markers_and_checkboxes() {
        let l = list_line(&chars("  - [x] done")).unwrap();
        assert_eq!(l.checkbox, Some(4));
        assert!(l.done);
        assert_eq!(l.text_start, 8);

        let l = list_line(&chars("3. third")).unwrap();
        assert_eq!(l.checkbox, None);
        assert_eq!(l.text_start, 3);

        assert!(list_line(&chars("-x")).is_none());
        assert_eq!(list_line(&chars("- ")).unwrap().text_start, 2);
    }

    #[test]
    fn highlights_mark_headings_tags_and_done_tasks() {
        let lines = Lines::from("# Title #tag\n- [x] done\n");
        let hl = highlights(&lines, &Scheme::mono(), None);
        let at = |row, start, end| {
            hl.iter()
                .find(|h| h.start == Index2::new(row, start) && h.end == Index2::new(row, end))
                .unwrap_or_else(|| panic!("no range {row}:{start}..={end}"))
        };
        assert_eq!(at(0, 8, 11).style.fg, Some(muted()));
        assert!(at(0, 2, 11).style.add_modifier.contains(Modifier::BOLD));
        assert!(
            at(1, 0, 9)
                .style
                .add_modifier
                .contains(Modifier::CROSSED_OUT)
        );
    }

    #[test]
    fn highlights_underline_wikilinks() {
        let lines = Lines::from("see [[B]]\n");
        let hl = highlights(&lines, &Scheme::mono(), None);
        let at = |start, end| {
            hl.iter()
                .find(|h| h.start == Index2::new(0, start) && h.end == Index2::new(0, end))
                .unwrap_or_else(|| panic!("no range {start}..={end}"))
        };
        assert_eq!(at(4, 5).style.fg, Some(muted()));
        assert!(at(6, 6).style.add_modifier.contains(Modifier::UNDERLINED));
        assert_eq!(at(7, 8).style.fg, Some(muted()));
    }

    #[test]
    fn color_scheme_uses_theme_tokens() {
        let lines = Lines::from("# T `c` #x [[L]]\n- [ ] t\n");
        let hl = highlights(&lines, &Scheme::color(), None);
        let at = |row, start, end| {
            hl.iter()
                .find(|h| h.start == Index2::new(row, start) && h.end == Index2::new(row, end))
                .unwrap_or_else(|| panic!("no range {row}:{start}..={end}"))
        };
        let title = at(0, 2, 15).style;
        assert_eq!(title.fg, Some(accent()));
        assert!(title.add_modifier.contains(Modifier::BOLD));
        assert_eq!(at(0, 5, 5).style.fg, Some(accent()));
        assert_eq!(at(0, 8, 9).style.fg, Some(warn()));
        let link = at(0, 13, 13).style;
        assert_eq!(link.fg, Some(accent()));
        assert!(link.add_modifier.contains(Modifier::UNDERLINED));
        assert_eq!(at(1, 0, 1).style.fg, Some(rust()));
        assert_eq!(at(1, 2, 4).style.fg, Some(accent()));
    }

    #[test]
    fn first_line_is_not_auto_styled_as_heading() {
        let lines = Lines::from("plain title\nbody\n");
        let hl = highlights(&lines, &Scheme::color(), None);
        assert!(!hl.iter().any(|h| {
            h.start == Index2::new(0, 0)
                && h.end == Index2::new(0, 10)
                && h.style.fg == Some(accent())
                && h.style.add_modifier.contains(Modifier::BOLD)
        }));
    }

    #[test]
    fn live_preview_keeps_list_markers_visible() {
        let lines = Lines::from("# Title\n- one\n2. two\n");
        let hl = highlights(&lines, &Scheme::color(), Some(0));
        let dash = hl
            .iter()
            .find(|h| h.start == Index2::new(1, 0) && h.end == Index2::new(1, 1))
            .expect("list dash");
        assert_eq!(dash.style.fg, Some(rust()));
        assert_ne!(dash.style.fg, Some(background()));
        let num = hl
            .iter()
            .find(|h| h.start == Index2::new(2, 0) && h.end == Index2::new(2, 2))
            .expect("ordered marker");
        assert_eq!(num.style.fg, Some(rust()));
    }

    #[test]
    fn fenced_code_body_is_code_style() {
        let lines = Lines::from("```\nx\n```\n");
        let hl = highlights(&lines, &Scheme::color(), None);
        let body = hl
            .iter()
            .find(|h| h.start == Index2::new(1, 0))
            .expect("fenced body range");
        assert_eq!(body.style, Scheme::color().code);
    }

    #[test]
    fn highlights_mark_obsidian_inline_syntax() {
        let lines = Lines::from("==hot== ~~old~~ %%no%% [[Plan|today]]\n");
        let hl = highlights(&lines, &Scheme::color(), None);
        let at = |start, end| {
            hl.iter()
                .find(|h| h.start == Index2::new(0, start) && h.end == Index2::new(0, end))
                .unwrap_or_else(|| panic!("no range {start}..={end}"))
        };
        assert_eq!(at(2, 4).style.bg, Some(warn()));
        assert!(
            at(10, 12)
                .style
                .add_modifier
                .contains(Modifier::CROSSED_OUT)
        );
        assert!(at(18, 19).style.add_modifier.contains(Modifier::ITALIC));
        assert_eq!(at(30, 34).style.fg, Some(accent()));
        assert_eq!(at(25, 29).style.fg, Some(muted()));
    }

    #[test]
    fn highlights_color_callouts_and_their_body() {
        let lines = Lines::from("> [!warning] Careful\n> mind the edge\nplain\n");
        let hl = highlights(&lines, &Scheme::color(), None);
        let row = |row, start| {
            hl.iter()
                .find(|h| h.start == Index2::new(row, start))
                .unwrap_or_else(|| panic!("no range on {row}:{start}"))
        };
        assert_eq!(row(0, 2).style.fg, Some(muted()));
        assert_eq!(row(0, 13).style.fg, Some(warn()));
        assert!(row(0, 13).style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(row(1, 1).style.fg, Some(warn()));
        assert!(hl.iter().all(|h| h.start.row != 2));
    }

    #[test]
    fn live_preview_conceals_chrome_away_from_cursor() {
        let lines = Lines::from("# Title\n**bold**\n");
        let sc = Scheme::color();
        let hl = highlights(&lines, &sc, Some(1));
        let hash = hl
            .iter()
            .find(|h| h.start == Index2::new(0, 0) && h.end == Index2::new(0, 1))
            .expect("heading hashes");
        assert_eq!(hash.style.fg, Some(background()));
        let stars = hl
            .iter()
            .find(|h| h.start == Index2::new(1, 0) && h.end == Index2::new(1, 1))
            .expect("bold markers on focused line");
        assert_ne!(stars.style.fg, Some(background()));
        assert_eq!(stars.style.fg, Some(muted()));
    }
}
