//! Menu bar, tab bar, find bar, status bar and shortcut hints.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::{
    bar_style, chip_style, dim_style, marker_style, selected_style, soft_chip_style, status_color,
};
use crate::app::{App, Overlay, menu::MENUS};
use crate::highlight::Language;
use crate::keymap::Command;
use crate::theme::{accent, muted, ok, surface, surface_raised, text_primary, warn};

/// Keeps the end of `s`, which is the informative part of a path.
fn fit_end(s: &str, width: usize) -> String {
    let len = s.chars().count();
    if len <= width {
        return s.to_owned();
    }
    let keep = width.saturating_sub(1);
    format!("…{}", s.chars().skip(len - keep).collect::<String>())
}

fn fit(s: &str, width: usize) -> String {
    if s.chars().count() <= width {
        return s.to_owned();
    }
    let keep = width.saturating_sub(1);
    format!("{}…", s.chars().take(keep).collect::<String>())
}

pub(super) fn draw_menu_bar(f: &mut Frame, app: &mut App, area: Rect) {
    f.render_widget(Block::new().style(bar_style()), area);
    let open = match app.overlay {
        Overlay::Menu(m) => Some(m.top),
        _ => None,
    };
    let mut x = area.x;
    let mut spans = Vec::new();
    for (i, menu) in MENUS.iter().enumerate() {
        let label = format!(" {} ", menu.title);
        let w = label.chars().count() as u16;
        if open == Some(i) {
            spans.push(Span::styled("▎", marker_style()));
            spans.push(Span::styled(
                label,
                selected_style().remove_modifier(Modifier::BOLD),
            ));
            app.hits
                .menu_titles
                .push(Rect::new(x, area.y, w.saturating_add(1), 1));
            x += w + 1;
        } else {
            spans.push(Span::styled(label, dim_style()));
            app.hits.menu_titles.push(Rect::new(x, area.y, w, 1));
            x += w;
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
    let brand = "forge-pad ";
    let w = brand.len() as u16;
    if area.width > x - area.x + w {
        let r = Rect::new(area.right() - w, area.y, w, 1);
        f.render_widget(Paragraph::new(brand).style(dim_style()), r);
    }
}

pub(super) fn draw_tabs(f: &mut Frame, app: &mut App, area: Rect) {
    f.render_widget(Block::new().style(Style::new().bg(surface())), area);
    app.hits.tabs_bar = area;
    let dim_s = Style::new().fg(muted()).bg(surface());
    let plus = " + ";
    let width = area.width as usize;
    let n = app.docs.len().max(1);
    let chrome = 8;
    let per_tab = width.saturating_sub(plus.len() + 4) / n;
    let title_w = per_tab.saturating_sub(chrome).clamp(6, 28);

    let mut items: Vec<(Vec<Span>, usize)> = Vec::with_capacity(app.docs.len());
    for (i, doc) in app.docs.iter().enumerate() {
        let active = i == app.active;
        let style = if active {
            Style::new()
                .bg(surface_raised())
                .fg(text_primary())
                .add_modifier(Modifier::BOLD)
        } else {
            dim_s
        };
        let mut spans = Vec::new();
        if active {
            spans.push(Span::styled(
                "▎",
                Style::new().bg(surface_raised()).fg(accent()),
            ));
        }
        let numbered = app.docs.len() > 1;
        let title = fit(&doc.title(), title_w);
        let text = if numbered {
            format!(" {} {} ", i + 1, title)
        } else {
            format!(" {} ", title)
        };
        spans.push(Span::styled(text, style));
        if doc.modified {
            spans.push(Span::styled(
                "●",
                Style::new()
                    .bg(if active { surface_raised() } else { surface() })
                    .fg(warn()),
            ));
        }
        if active {
            spans.push(Span::styled(" × ", style.remove_modifier(Modifier::BOLD)));
        } else {
            spans.push(Span::styled(" ", style));
        }
        spans.push(Span::raw(" "));
        let w: usize = spans.iter().map(|s| s.width()).sum();
        items.push((spans, w));
    }

    let n = items.len();
    let widths: Vec<usize> = items.iter().map(|(_, w)| *w).collect();
    let sum = |a: usize, b: usize| widths[a..=b].iter().sum::<usize>();
    let fit_window = |avail: usize| -> (usize, usize) {
        let mut start = 0;
        while start < app.active && sum(start, app.active) > avail {
            start += 1;
        }
        let mut end = app.active;
        while end + 1 < n && sum(start, end + 1) <= avail {
            end += 1;
        }
        (start, end)
    };
    let avail = width.saturating_sub(plus.len());
    let (mut start, mut end) = fit_window(avail);
    let clipped = start > 0 || end + 1 < n;
    if clipped {
        (start, end) = fit_window(avail.saturating_sub(2));
    }

    let mut spans: Vec<Span> = Vec::new();
    let mut x = area.x;
    if start > 0 {
        let chev = "‹";
        spans.push(Span::styled(chev, soft_chip_style()));
        app.hits.tab_overflow_left = Some((start - 1, Rect::new(x, area.y, 1, 1)));
        x += 1;
    }
    for (i, (item, w)) in items.into_iter().enumerate() {
        if i < start || i > end {
            continue;
        }
        let rect = Rect::new(x, area.y, w as u16, 1);
        if i == app.active {
            // " × " sits before the trailing gap space.
            app.hits.tab_close = Rect::new(x + w as u16 - 4, area.y, 3, 1);
            app.hits
                .tabs
                .push((i, Rect::new(x, area.y, (w as u16).saturating_sub(4), 1)));
        } else {
            app.hits.tabs.push((i, rect));
        }
        spans.extend(item);
        x += w as u16;
    }
    if end + 1 < n {
        let chev = "›";
        spans.push(Span::styled(chev, soft_chip_style()));
        app.hits.tab_overflow_right = Some((end + 1, Rect::new(x, area.y, 1, 1)));
        x += 1;
    }
    let used = (x - area.x) as usize;
    spans.push(Span::raw(
        " ".repeat(width.saturating_sub(used + plus.len())),
    ));
    spans.push(Span::styled(plus, soft_chip_style()));
    app.hits.tab_new = Rect::new(
        area.right().saturating_sub(plus.len() as u16),
        area.y,
        plus.len() as u16,
        1,
    );
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

pub(super) fn draw_find(f: &mut Frame, app: &mut App, area: Rect) {
    f.render_widget(Block::new().style(bar_style()), area);
    let find = &app.find;
    let label = " Find ";
    let case = if find.case_sensitive { " Aa " } else { " aa " };
    let prev = " ‹ ";
    let next = " › ";
    let close = " × ";
    let count = match_summary(app);
    let right_parts = format!(" {count} ");
    let controls_w =
        (case.len() + prev.len() + next.len() + close.len() + right_parts.chars().count()) as u16;
    let label_w = label.len() as u16;
    let input_w = area.width.saturating_sub(label_w + controls_w + 1);
    let text = fit(&find.input.text, input_w as usize);
    let input_style = if find.focused {
        Style::new().fg(text_primary()).bg(surface_raised())
    } else {
        bar_style()
    };
    let case_style = if find.case_sensitive {
        chip_style()
    } else {
        soft_chip_style()
    };

    let mut x = area.x;
    let mut spans = vec![Span::styled(
        label,
        bar_style().fg(accent()).add_modifier(Modifier::BOLD),
    )];
    x += label_w;

    let field = format!("{text:<width$}", width = input_w as usize);
    spans.push(Span::styled(format!(" {field}"), input_style));
    let field_rect = Rect::new(x, area.y, input_w.saturating_add(1), 1);
    app.hits.find_bar = field_rect;
    x += input_w + 1;

    spans.push(Span::styled(right_parts.clone(), dim_style()));
    x += right_parts.chars().count() as u16;

    spans.push(Span::styled(case, case_style));
    app.hits.find_case = Rect::new(x, area.y, case.len() as u16, 1);
    x += case.len() as u16;

    spans.push(Span::styled(prev, soft_chip_style()));
    app.hits.find_prev = Rect::new(x, area.y, prev.len() as u16, 1);
    x += prev.len() as u16;

    spans.push(Span::styled(next, soft_chip_style()));
    app.hits.find_next = Rect::new(x, area.y, next.len() as u16, 1);
    x += next.len() as u16;

    spans.push(Span::styled(close, soft_chip_style()));
    app.hits.find_close = Rect::new(x, area.y, close.len() as u16, 1);

    f.render_widget(Paragraph::new(Line::from(spans)), area);
    if find.focused && matches!(app.overlay, Overlay::None) {
        let col = find.input.cursor.min(input_w.saturating_sub(1) as usize) as u16;
        f.set_cursor_position((area.x + label_w + 1 + col, area.y));
    }
}

fn match_summary(app: &App) -> String {
    let query = &app.find.input.text;
    if query.is_empty() {
        return "type to search".into();
    }
    let doc = app.doc();
    let all = crate::search::find_all(&doc.editor.lines, query, app.find.case_sensitive, 10_000);
    if all.is_empty() {
        return "no matches".into();
    }
    let current = doc
        .selection_range()
        .and_then(|(s, _)| all.iter().position(|m| m.start == s));
    match current {
        Some(i) => format!("{} of {}", i + 1, all.len()),
        None => format!("{} matches", all.len()),
    }
}

pub(super) fn draw_status(f: &mut Frame, app: &mut App, area: Rect) {
    f.render_widget(Block::new().style(bar_style()), area);
    let doc = app.doc();
    let c = doc.cursor();
    let rich_label = match (doc.language, doc.live) {
        (Language::Markdown, true) => " live ".to_owned(),
        (Language::Markdown, false) => " raw ".to_owned(),
        (Language::Code(ext), true) => format!(" {ext} "),
        (Language::Code(_), false) => " plain ".to_owned(),
        (Language::Plain, true) => " rich ".to_owned(),
        (Language::Plain, false) => " text ".to_owned(),
    };
    let rich_style = if doc.live {
        soft_chip_style()
    } else {
        dim_style()
    };
    let ln = format!(" Ln {}, Col {} ", c.row + 1, c.col + 1);
    let enc = doc.encoding.name().to_owned();
    let eol = doc.line_ending.label().to_owned();
    let dirty = doc.modified;
    let state = if dirty {
        (" ● modified ", Style::new().fg(warn()).bg(surface()))
    } else {
        (" ● saved ", Style::new().fg(ok()).bg(surface()))
    };

    let right_w = (ln.chars().count()
        + 1
        + rich_label.chars().count()
        + 3
        + enc.chars().count()
        + 3
        + eol.chars().count()
        + state.0.chars().count()) as u16;

    let left_w = area.width.saturating_sub(right_w) as usize;
    let (text, style) = match &app.status {
        Some(s) => (
            fit(&format!("● {}", s.text), left_w.saturating_sub(1)),
            bar_style().fg(status_color(s.kind)),
        ),
        None => {
            let name = doc
                .path
                .as_ref()
                .map_or_else(|| doc.title(), |p| p.display().to_string());
            (
                fit_end(&name, left_w.saturating_sub(1)),
                bar_style().fg(text_primary()),
            )
        }
    };
    f.render_widget(Paragraph::new(format!(" {text}")).style(style), area);

    if area.width <= right_w {
        return;
    }
    let r = Rect::new(area.right() - right_w, area.y, right_w, 1);
    let mut x = r.x;
    let mut spans = Vec::new();
    spans.push(Span::styled(ln.clone(), dim_style()));
    x += ln.chars().count() as u16;
    spans.push(Span::styled("·", dim_style()));
    x += 1;
    app.hits.status_rich = Rect::new(x, area.y, rich_label.chars().count() as u16, 1);
    spans.push(Span::styled(rich_label, rich_style));
    spans.push(Span::styled(" · ", dim_style()));
    spans.push(Span::styled(enc, dim_style()));
    spans.push(Span::styled(" · ", dim_style()));
    spans.push(Span::styled(eol, dim_style()));
    spans.push(Span::styled(state.0, state.1));
    f.render_widget(Paragraph::new(Line::from(spans)), r);
}

pub(super) fn draw_hints(f: &mut Frame, app: &mut App, area: Rect) {
    const HINTS: &[(&str, &str, Command)] = &[
        ("^N", "New", Command::New),
        ("^O", "Open", Command::Open),
        ("^S", "Save", Command::Save),
        ("^F", "Find", Command::Find),
        ("^L", "Rich", Command::ToggleRich),
        ("^Z", "Undo", Command::Undo),
        ("^Q", "Quit", Command::Quit),
        ("F10", "Menu", Command::Menu),
        ("F1", "Help", Command::Help),
    ];
    f.render_widget(Block::new().style(bar_style()), area);
    let mut spans = vec![Span::raw(" ")];
    let mut used = 1usize;
    let mut x = area.x + 1;
    for (key, label, cmd) in HINTS {
        let key_s = format!(" {key} ");
        let label_s = format!("{label} ");
        let w = key_s.len() + label_s.len() + 1;
        if used + w > area.width as usize {
            break;
        }
        used += w;
        let key_w = key_s.len() as u16;
        spans.push(Span::styled(key_s, soft_chip_style()));
        app.hits.hints.push((*cmd, Rect::new(x, area.y, key_w, 1)));
        x += key_w;
        spans.push(Span::styled(label_s.clone(), dim_style()));
        x += label_s.len() as u16;
        spans.push(Span::raw(" "));
        x += 1;
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}
