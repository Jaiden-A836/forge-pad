//! Modal overlays: menus, prompts, confirmations, help and messages.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Wrap};

use super::{bar_style, centered, clear_box, selected_style};
use crate::app::menu::MENUS;
use crate::app::{App, Confirm, Overlay, Prompt, PromptKind};
use crate::theme::{accent, border, muted, text_primary};

pub(super) fn draw(f: &mut Frame, app: &mut App, area: Rect) {
    match &app.overlay {
        Overlay::None => {}
        Overlay::Menu(_) => draw_menu(f, app, area),
        Overlay::Prompt(p) => draw_prompt(f, p, area),
        Overlay::Confirm(c) => draw_confirm(f, app, c, area),
        Overlay::Help => draw_help(f, area),
        Overlay::Message(m) => draw_message(f, m, area),
    }
}

fn framed(title: &str) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border()))
        .title(format!(" {title} "))
        .title_style(Style::new().fg(accent()).add_modifier(Modifier::BOLD))
        .style(bar_style())
}

fn draw_menu(f: &mut Frame, app: &mut App, area: Rect) {
    let Overlay::Menu(state) = app.overlay else {
        return;
    };
    let menu = &MENUS[state.top];
    let label_w = menu
        .items
        .iter()
        .map(|i| i.label.chars().count())
        .max()
        .unwrap_or(0);
    let key_w = menu
        .items
        .iter()
        .map(|i| i.shortcut.chars().count())
        .max()
        .unwrap_or(0);
    let w = (label_w + key_w + 7) as u16;
    let h = menu.items.len() as u16 + 2;
    let x = app
        .hits
        .menu_titles
        .get(state.top)
        .map_or(area.x, |r| r.x)
        .min(area.right().saturating_sub(w));
    let rect = Rect::new(
        x,
        area.y + 1,
        w.min(area.width),
        h.min(area.height.saturating_sub(1)),
    );
    clear_box(f, rect);
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border()))
        .style(bar_style());
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    app.hits.dropdown = rect;
    for (i, item) in menu.items.iter().enumerate() {
        let y = inner.y + i as u16;
        if y >= inner.bottom() {
            break;
        }
        let row = Rect::new(inner.x, y, inner.width, 1);
        let style = if i == state.item {
            selected_style()
        } else {
            bar_style()
        };
        let pad = (inner.width as usize)
            .saturating_sub(item.label.chars().count() + item.shortcut.chars().count() + 2);
        let text = format!(" {}{}{} ", item.label, " ".repeat(pad), item.shortcut);
        f.render_widget(Paragraph::new(text).style(style), row);
        app.hits.menu_items.push(row);
    }
}

fn draw_prompt(f: &mut Frame, p: &Prompt, area: Rect) {
    let title = match p.kind {
        PromptKind::Open => "Open file",
        PromptKind::SaveAs => "Save as",
        PromptKind::GotoLine => "Go to line",
    };
    let hint = match p.kind {
        PromptKind::GotoLine => "Enter: go   Esc: cancel",
        _ => "Enter: accept   Tab: complete path   Esc: cancel",
    };
    let w = area.width.saturating_sub(4).clamp(30, 90);
    let rect = centered(area, w, 4);
    clear_box(f, rect);
    let block = framed(title);
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    let field_w = inner.width.saturating_sub(1) as usize;
    // Show the tail of long paths so the cursor stays visible.
    let skip = p.input.cursor.saturating_sub(field_w.saturating_sub(1));
    let shown: String = p.input.text.chars().skip(skip).take(field_w).collect();
    f.render_widget(
        Paragraph::new(format!(" {shown}")).style(Style::new().fg(text_primary())),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    f.render_widget(
        Paragraph::new(format!(" {hint}")).style(Style::new().fg(muted())),
        Rect::new(inner.x, inner.y + 1, inner.width, 1),
    );
    let col = (p.input.cursor - skip) as u16 + 1;
    f.set_cursor_position((inner.x + col.min(inner.width.saturating_sub(1)), inner.y));
}

fn draw_confirm(f: &mut Frame, app: &App, confirm: &Confirm, area: Rect) {
    let (title, body, keys): (&str, String, &str) = match confirm {
        Confirm::Unsaved { .. } => (
            "Unsaved changes",
            format!("Save changes to \"{}\" before closing?", app.doc().title()),
            "[S]ave    [D]iscard    [C]ancel",
        ),
        Confirm::Overwrite { path, .. } => (
            "File exists",
            format!("{} already exists. Replace it?", path.display()),
            "[Y]es, replace    [N]o",
        ),
        Confirm::ChangedOnDisk { .. } => (
            "File changed on disk",
            format!(
                "\"{}\" was modified by another program since it was opened. Overwrite it?",
                app.doc().title()
            ),
            "[Y]es, overwrite    [N]o",
        ),
    };
    let w = area.width.saturating_sub(4).clamp(30, 64);
    let rect = centered(area, w, 6);
    clear_box(f, rect);
    let block = framed(title);
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    f.render_widget(
        Paragraph::new(body)
            .wrap(Wrap { trim: true })
            .style(Style::new().fg(text_primary())),
        Rect::new(
            inner.x + 1,
            inner.y,
            inner.width.saturating_sub(2),
            inner.height.saturating_sub(1),
        ),
    );
    f.render_widget(
        Paragraph::new(keys).style(Style::new().fg(accent()).add_modifier(Modifier::BOLD)),
        Rect::new(
            inner.x + 1,
            inner.bottom().saturating_sub(1),
            inner.width.saturating_sub(2),
            1,
        ),
    );
}

fn draw_message(f: &mut Frame, message: &str, area: Rect) {
    let w = area.width.saturating_sub(4).clamp(30, 70);
    let rect = centered(area, w, 7);
    clear_box(f, rect);
    let block = framed("Error");
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    f.render_widget(
        Paragraph::new(message.to_owned())
            .wrap(Wrap { trim: true })
            .style(Style::new().fg(text_primary())),
        Rect::new(
            inner.x + 1,
            inner.y,
            inner.width.saturating_sub(2),
            inner.height.saturating_sub(1),
        ),
    );
    f.render_widget(
        Paragraph::new("Press Enter or Esc").style(Style::new().fg(muted())),
        Rect::new(
            inner.x + 1,
            inner.bottom().saturating_sub(1),
            inner.width.saturating_sub(2),
            1,
        ),
    );
}

fn draw_help(f: &mut Frame, area: Rect) {
    const ROWS: &[(&str, &str)] = &[
        ("Ctrl+N / Ctrl+O", "New / open document"),
        ("Ctrl+S", "Save"),
        ("Ctrl+Shift+S or F12", "Save as"),
        ("Ctrl+W", "Close document"),
        ("Ctrl+PgUp / PgDn", "Previous / next document"),
        ("Ctrl+Q", "Quit (asks about unsaved changes)"),
        ("Ctrl+Z", "Undo"),
        ("Ctrl+Shift+Z or Ctrl+Y", "Redo"),
        ("Ctrl+C / X / V", "Copy / cut / paste"),
        ("Ctrl+A", "Select all"),
        ("Shift+arrows", "Extend selection"),
        ("Ctrl+←/→  Home/End", "Word / line navigation"),
        ("Ctrl+Home / End", "Start / end of document"),
        (
            "Ctrl+F",
            "Find (Enter next, Shift+Enter previous, Alt+C match case)",
        ),
        ("F3 / Shift+F3", "Find next / previous"),
        ("Ctrl+G", "Go to line"),
        ("Ctrl+L", "Toggle live markdown / syntax highlighting"),
        ("F10", "Menu bar"),
        (
            "Mouse",
            "Click, drag, double/triple-click; hold Shift for terminal selection",
        ),
    ];
    let key_w = ROWS.iter().map(|r| r.0.chars().count()).max().unwrap_or(0);
    let w = area.width.saturating_sub(4).min(key_w as u16 + 62);
    let h = ROWS.len() as u16 + 4;
    let rect = centered(area, w, h);
    clear_box(f, rect);
    let block = framed("Keyboard shortcuts");
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    let lines: Vec<Line> = ROWS
        .iter()
        .map(|(k, d)| {
            Line::from(vec![
                Span::styled(format!(" {k:<key_w$}  "), Style::new().fg(accent())),
                Span::styled((*d).to_owned(), Style::new().fg(text_primary())),
            ])
        })
        .chain([
            Line::from(""),
            Line::styled(" Esc: close", Style::new().fg(muted())),
        ])
        .collect();
    f.render_widget(Paragraph::new(lines), inner);
}
