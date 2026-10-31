//! Rendering. Reads application state and records mouse hit regions; never edits text.

use edtui::{EditorTheme, EditorView, Highlight, Index2, LineNumbers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, Clear, Paragraph, Widget};

use crate::app::{App, Overlay, StatusKind};
use crate::search;
use crate::theme::{
    accent, background, err, highlight_mod, muted, ok, surface, surface_raised, text_primary,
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

pub(crate) fn selected_style() -> Style {
    Style::new()
        .fg(accent())
        .bg(surface_raised())
        .add_modifier(highlight_mod() | Modifier::BOLD)
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    f.render_widget(Block::new().style(Style::new().bg(background())), area);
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
    chrome::draw_hints(f, hints);
    overlays::draw(f, app, area);
}

fn draw_editor(f: &mut Frame, app: &mut App, area: Rect) {
    app.hits.editor = area;
    let wrap = app.cfg.editor.wrap;
    let tab_width = app.cfg.editor.tab_width;
    let numbers = if app.cfg.editor.line_numbers {
        LineNumbers::Absolute
    } else {
        LineNumbers::None
    };
    let highlights = if app.find.open && !app.find.input.text.is_empty() {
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
    let cursor_free = matches!(app.overlay, Overlay::None) && !(app.find.open && app.find.focused);
    let doc = app.doc_mut();
    doc.sync_selection_for_render();
    doc.editor.set_highlights(highlights);
    let theme = EditorTheme::default()
        .base(Style::new().fg(text_primary()).bg(background()))
        .selection_style(
            Style::new()
                .bg(surface_raised())
                .fg(text_primary())
                .add_modifier(highlight_mod()),
        )
        .line_numbers_style(Style::new().fg(muted()).bg(background()))
        .hide_cursor()
        .hide_status_line();
    EditorView::new(&mut doc.editor)
        .wrap(wrap)
        .tab_width(tab_width)
        .line_numbers(numbers)
        .theme(theme)
        .render(area, f.buffer_mut());
    if cursor_free
        && let Some(pos) = doc.editor.cursor_screen_position()
        && area.contains(pos)
    {
        f.set_cursor_position(pos);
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
