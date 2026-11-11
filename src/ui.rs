//! Rendering. Reads application state and records mouse hit regions; never edits text.

use edtui::{EditorTheme, EditorView, Highlight, Index2, LineNumbers, SyntaxHighlighter};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Widget};

use crate::app::{App, Overlay, StatusKind};
use crate::highlight::Language;
use crate::search;
use crate::theme::{
    accent, background, border, emphasis_style, err, highlight_mod, muted, ok, surface,
    surface_raised, text_primary,
};

mod chrome;
mod overlays;

/// Most search matches highlighted at once.
const MAX_HIGHLIGHTS: usize = 2000;
const MIN_WIDTH: u16 = 24;
const MIN_HEIGHT: u16 = 6;

pub(crate) fn bar_style() -> Style {
    Style::new().fg(text_primary()).bg(surface())
}

pub(crate) fn dim_style() -> Style {
    Style::new().fg(muted()).bg(surface())
}

pub(crate) fn selected_style() -> Style {
    Style::new()
        .fg(text_primary())
        .bg(surface_raised())
        .add_modifier(highlight_mod() | Modifier::BOLD)
}

pub(crate) fn marker_style() -> Style {
    Style::new().fg(accent()).bg(surface_raised())
}

pub(crate) fn chip_style() -> Style {
    Style::new()
        .fg(background())
        .bg(accent())
        .add_modifier(Modifier::BOLD)
}

pub(crate) fn soft_chip_style() -> Style {
    Style::new().fg(accent()).bg(surface_raised())
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    f.render_widget(
        Block::new().style(Style::new().bg(background()).fg(text_primary())),
        area,
    );
    app.hits = Default::default();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let msg = Paragraph::new("Terminal too small").style(Style::new().fg(muted()));
        f.render_widget(msg, area);
        return;
    }
    let find_rows = u16::from(app.find.open);
    let [menu, tabs, editor, find, status, hints] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(find_rows),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    chrome::draw_menu_bar(f, app, menu);
    chrome::draw_tabs(f, app, tabs);
    draw_editor(f, app, editor);
    if app.find.open {
        chrome::draw_find(f, app, find);
    }
    chrome::draw_status(f, app, status);
    chrome::draw_hints(f, app, hints);
    overlays::draw(f, app, area);
}

fn draw_editor(f: &mut Frame, app: &mut App, area: Rect) {
    let wrap = app.cfg.editor.wrap;
    let tab_width = app.cfg.editor.tab_width;
    let numbers = if app.cfg.editor.line_numbers {
        LineNumbers::Absolute
    } else {
        LineNumbers::None
    };
    // Side inset so the gutter can sit left of the prose column (same idea as notes-rs).
    const PAD: u16 = 2;
    let pad = if area.width > PAD * 2 + 8 { PAD } else { 0 };
    let full = Rect::new(
        area.x + pad,
        area.y,
        area.width.saturating_sub(pad.saturating_mul(2)),
        area.height,
    );
    let gutter = if app.cfg.editor.line_numbers {
        (app.doc().editor.lines.len().max(1).to_string().len() + 1) as u16
    } else {
        0
    };
    let start_x = full.x.saturating_sub(gutter).max(area.x);
    let editor_area = Rect::new(
        start_x,
        full.y,
        (full.x + full.width).saturating_sub(start_x),
        full.height,
    );
    // Hit target is the text column only so clicks on the gutter don't move the caret.
    app.hits.editor = Rect::new(
        start_x + gutter,
        editor_area.y,
        editor_area.width.saturating_sub(gutter),
        editor_area.height,
    );
    let mut highlights = if app.find.open && !app.find.input.text.is_empty() {
        let doc = app.doc();
        search::find_all(
            &doc.editor.lines,
            &app.find.input.text,
            app.find.case_sensitive,
            MAX_HIGHLIGHTS,
        )
        .into_iter()
        .map(|m| {
            let end = Index2::new(m.start.row, m.start.col + m.len.saturating_sub(1));
            Highlight::new(m.start, end, Style::new().bg(surface_raised()).fg(accent()))
        })
        .collect()
    } else {
        Vec::new()
    };
    // Find matches first: edtui applies the first matching range.
    highlights.extend(app.doc().rich_highlights.iter().cloned());
    let syntax = match (app.doc().live, app.doc().language) {
        (true, Language::Code(ext)) => SyntaxHighlighter::new("base16-ocean-dark", ext).ok(),
        _ => None,
    };
    // Match notes-rs: paint a drawn accent cursor; hide it while chrome has focus.
    let cursor_free = matches!(app.overlay, Overlay::None) && !(app.find.open && app.find.focused);
    let cursor = if cursor_free {
        emphasis_style()
    } else {
        Style::reset()
    };
    let doc = app.doc_mut();
    doc.sync_selection_for_render();
    doc.editor.set_highlights(highlights);
    let theme = EditorTheme::default()
        .base(Style::new().fg(text_primary()).bg(background()))
        .cursor_style(cursor)
        .selection_style(
            Style::new()
                .bg(surface_raised())
                .add_modifier(highlight_mod()),
        )
        .line_numbers_style(Style::new().fg(muted()).bg(background()))
        .hide_status_line();
    EditorView::new(&mut doc.editor)
        .wrap(wrap)
        .tab_width(tab_width)
        .line_numbers(numbers)
        .theme(theme)
        .syntax_highlighter(syntax)
        .render(editor_area, f.buffer_mut());
    if doc.path.is_none()
        && !doc.modified
        && doc.editor.lines.len() == 1
        && doc.editor.lines.len_col(0).unwrap_or(0) == 0
    {
        draw_empty_hint(f, app.hits.editor);
    }
}

pub(crate) fn status_color(kind: StatusKind) -> ratatui::style::Color {
    match kind {
        StatusKind::Info => ok(),
        StatusKind::Error => err(),
    }
}

/// A rectangle of the given size centred in `area`, clamped to fit.
pub(crate) fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

pub(crate) fn clear_box(f: &mut Frame, rect: Rect) {
    f.render_widget(Clear, rect);
    f.render_widget(Block::new().style(bar_style()), rect);
}

/// Dim the area behind a modal so focus stays on the dialog.
pub(crate) fn dim_backdrop(f: &mut Frame, area: Rect) {
    f.render_widget(
        Block::new().style(
            Style::new()
                .fg(muted())
                .bg(background())
                .add_modifier(Modifier::DIM),
        ),
        area,
    );
}

pub(crate) fn overlay_block(title: &str, bottom: &str) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(accent()))
        .style(bar_style())
        .title(Span::styled(format!(" {title} "), Style::new().fg(muted())))
        .title_bottom(
            Line::from(Span::styled(
                format!(" {bottom} "),
                Style::new().fg(muted()),
            ))
            .centered(),
        )
}

pub(crate) fn danger_block(title: &str) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(err()))
        .style(bar_style())
        .title(Span::styled(
            format!(" {title} "),
            Style::new().fg(err()).add_modifier(Modifier::BOLD),
        ))
}

pub(crate) fn menu_block() -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border()))
        .style(bar_style())
}

/// Quiet orientation text shown over a blank, unsaved document.
fn draw_empty_hint(f: &mut Frame, area: Rect) {
    const LINES: [(&str, &str); 4] = [
        ("Start typing", ""),
        ("Ctrl+O", "open a file"),
        ("Ctrl+S", "save"),
        ("Click +", "new tab"),
    ];
    let rows = LINES.len() as u16;
    if area.height < rows + 2 || area.width < 30 {
        return;
    }
    let top = area.y + (area.height - rows) / 2;
    for (i, (key, label)) in LINES.iter().enumerate() {
        let line = if label.is_empty() {
            Line::from(Span::styled(*key, Style::new().fg(muted())))
        } else {
            Line::from(vec![
                Span::styled(*key, Style::new().fg(accent()).add_modifier(Modifier::BOLD)),
                Span::styled(format!("  {label}"), Style::new().fg(muted())),
            ])
        };
        let r = Rect::new(area.x, top + i as u16, area.width, 1);
        f.render_widget(Paragraph::new(line).alignment(Alignment::Center), r);
    }
}
