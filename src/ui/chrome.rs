//! Menu bar, tab bar, find bar, status bar and shortcut hints.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::{bar_style, selected_style, status_color};
use crate::app::{App, Overlay, menu::MENUS};
use crate::highlight::Language;
use crate::theme::{accent, muted, text_primary, warn};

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
        let style = if open == Some(i) {
            selected_style()
        } else {
            bar_style()
        };
        spans.push(Span::styled(label, style));
        app.hits.menu_titles.push(Rect::new(x, area.y, w, 1));
        x += w;
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
    let brand = "forge-pad ";
    let w = brand.len() as u16;
    if area.width > x - area.x + w {
        let r = Rect::new(area.right() - w, area.y, w, 1);
        f.render_widget(Paragraph::new(brand).style(bar_style().fg(muted())), r);
    }
}

pub(super) fn draw_tabs(f: &mut Frame, app: &mut App, area: Rect) {
    f.render_widget(
        Block::new().style(Style::new().bg(crate::theme::background())),
        area,
    );
    let mut x = area.x;
    let mut spans = Vec::new();
    for (i, doc) in app.docs.iter().enumerate() {
        let label = fit(&format!(" {} ", doc.title()), 26);
        let w = label.chars().count() as u16 + 2;
        if x + w > area.right() {
            break;
        }
        let style = if i == app.active {
            selected_style()
        } else {
            Style::new().fg(muted())
        };
        let dot = if doc.modified { "● " } else { "  " };
        spans.push(Span::styled(dot, style.fg(crate::theme::rust())));
        spans.push(Span::styled(label, style));
        app.hits.tabs.push(Rect::new(x, area.y, w, 1));
        x += w;
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

pub(super) fn draw_find(f: &mut Frame, app: &App, area: Rect) {
    f.render_widget(Block::new().style(bar_style()), area);
    let find = &app.find;
    let label = " Find: ";
    let case = if find.case_sensitive {
        " [Aa] "
    } else {
        " [aa] "
    };
    let count = match_summary(app);
    let right = format!("{count}{case}");
    let right_w = right.chars().count() as u16;
    let input_w = area.width.saturating_sub(label.len() as u16 + right_w);
    let text = fit(&find.input.text, input_w as usize);
    let line = Line::from(vec![
        Span::styled(label, bar_style().fg(accent()).add_modifier(Modifier::BOLD)),
        Span::styled(
            format!("{text:<width$}", width = input_w as usize),
            bar_style(),
        ),
        Span::styled(right, bar_style().fg(muted())),
    ]);
    f.render_widget(Paragraph::new(line), area);
    if find.focused && matches!(app.overlay, Overlay::None) {
        let col = find.input.cursor.min(input_w.saturating_sub(1) as usize) as u16;
        f.set_cursor_position((area.x + label.len() as u16 + col, area.y));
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

pub(super) fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    f.render_widget(Block::new().style(bar_style()), area);
    let doc = app.doc();
    let c = doc.cursor();
    let mut right = vec![format!("Ln {}, Col {}", c.row + 1, c.col + 1)];
    right.push(match (doc.language, doc.live) {
        (Language::Markdown, true) => "live".into(),
        (Language::Markdown, false) => "raw".into(),
        (Language::Code(ext), true) => ext.to_owned(),
        (Language::Code(_), false) => "plain".into(),
        (Language::Plain, _) => "text".into(),
    });
    right.push(doc.encoding.name().to_owned());
    right.push(doc.line_ending.label().to_owned());
    if doc.modified {
        right.push("Modified".into());
    }
    let right = format!(" {} ", right.join("  │  "));
    let right_w = right.chars().count() as u16;
    let left_w = area.width.saturating_sub(right_w) as usize;

    let (text, style) = match &app.status {
        Some(s) => (
            fit(&s.text, left_w.saturating_sub(1)),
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
    let left = format!(" {text}");
    f.render_widget(Paragraph::new(left).style(style), area);
    if area.width > right_w {
        let r = Rect::new(area.right() - right_w, area.y, right_w, 1);
        let style = if doc.modified {
            bar_style().fg(warn())
        } else {
            bar_style().fg(muted())
        };
        f.render_widget(Paragraph::new(right).style(style), r);
    }
}

pub(super) fn draw_hints(f: &mut Frame, area: Rect) {
    const HINTS: &[(&str, &str)] = &[
        ("^N", "New"),
        ("^O", "Open"),
        ("^S", "Save"),
        ("^F", "Find"),
        ("^L", "Rich"),
        ("^Z", "Undo"),
        ("^Q", "Quit"),
        ("F10", "Menu"),
        ("F1", "Help"),
    ];
    let mut spans = vec![Span::raw(" ")];
    let mut used = 1usize;
    for (key, label) in HINTS {
        let w = key.len() + label.len() + 3;
        if used + w > area.width as usize {
            break;
        }
        used += w;
        spans.push(Span::styled(
            *key,
            Style::new().fg(accent()).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {label}  "),
            Style::new().fg(muted()),
        ));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}
