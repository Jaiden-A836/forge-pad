//! Modal overlays: menus, prompts, confirmations, help and messages.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::{
    bar_style, centered, chip_style, clear_box, danger_block, dim_backdrop, marker_style,
    menu_block, overlay_block, selected_style, soft_chip_style,
};
use crate::app::menu::MENUS;
use crate::app::{App, Confirm, Overlay, PromptKind};
use crate::theme::{accent, background, err, surface_raised, text_primary};

pub(super) fn draw(f: &mut Frame, app: &mut App, area: Rect) {
    match &app.overlay {
        Overlay::None => {}
        Overlay::Menu(_) => draw_menu(f, app, area),
        Overlay::Prompt(_) => draw_prompt(f, app, area),
        Overlay::Confirm(_) => draw_confirm(f, app, area),
        Overlay::Help => draw_help(f, app, area),
        Overlay::Message(_) => draw_message(f, app, area),
    }
}

fn draw_button(f: &mut Frame, rect: Rect, label: &str, style: Style) {
    f.render_widget(Paragraph::new(label).style(style), rect);
}

fn accept_style(danger: bool) -> Style {
    if danger {
        Style::new()
            .bg(err())
            .fg(background())
            .add_modifier(Modifier::BOLD)
    } else {
        chip_style()
    }
}

fn cancel_style() -> Style {
    Style::new().bg(surface_raised()).fg(text_primary())
}

pub(super) fn draw_menu(f: &mut Frame, app: &mut App, area: Rect) {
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
    let w = (label_w + key_w + 8) as u16;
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
    let block = menu_block();
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    app.hits.dropdown = rect;
    app.hits.overlay = rect;
    for (i, item) in menu.items.iter().enumerate() {
        let y = inner.y + i as u16;
        if y >= inner.bottom() {
            break;
        }
        let row = Rect::new(inner.x, y, inner.width, 1);
        let selected = i == state.item;
        let pad = (inner.width as usize)
            .saturating_sub(item.label.chars().count() + item.shortcut.chars().count() + 4);
        let mut spans = Vec::new();
        if selected {
            spans.push(Span::styled("▎", marker_style()));
            spans.push(Span::styled(
                format!("{}{}{}", item.label, " ".repeat(pad), item.shortcut),
                selected_style(),
            ));
            spans.push(Span::styled(" ", selected_style()));
        } else {
            spans.push(Span::styled(
                format!(" {}{}{} ", item.label, " ".repeat(pad), item.shortcut),
                bar_style(),
            ));
        }
        f.render_widget(Paragraph::new(Line::from(spans)), row);
        app.hits.menu_items.push(row);
    }
}

fn draw_prompt(f: &mut Frame, app: &mut App, area: Rect) {
    let Overlay::Prompt(p) = &app.overlay else {
        return;
    };
    let title = match p.kind {
        PromptKind::Open => "Open file",
        PromptKind::SaveAs => "Save as",
        PromptKind::GotoLine => "Go to line",
    };
    let hint = match p.kind {
        PromptKind::GotoLine => "enter go · esc cancel · or click",
        _ => "enter accept · tab complete · esc cancel · or click",
    };
    let ok_label = match p.kind {
        PromptKind::GotoLine => " go ",
        _ => " open ",
    };
    let ok_label = if matches!(p.kind, PromptKind::SaveAs) {
        " save "
    } else {
        ok_label
    };
    dim_backdrop(f, area);
    let w = area.width.saturating_sub(4).clamp(36, 90);
    let rect = centered(area, w, 5);
    clear_box(f, rect);
    let block = overlay_block(title, hint);
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    app.hits.overlay = rect;

    let field_w = inner.width.saturating_sub(1) as usize;
    let skip = p.input.cursor.saturating_sub(field_w.saturating_sub(1));
    let shown: String = p.input.text.chars().skip(skip).take(field_w).collect();
    let field = Rect::new(inner.x, inner.y, inner.width, 1);
    f.render_widget(
        Paragraph::new(format!(" {shown}"))
            .style(Style::new().fg(text_primary()).bg(surface_raised())),
        field,
    );

    let by = inner.bottom().saturating_sub(1);
    let ok = ok_label;
    let cancel = " cancel ";
    let ok_rect = Rect::new(inner.x + 1, by, ok.len() as u16, 1);
    let cancel_rect = Rect::new(ok_rect.right() + 2, by, cancel.len() as u16, 1);
    draw_button(f, ok_rect, ok, accept_style(false));
    draw_button(f, cancel_rect, cancel, cancel_style());
    app.hits.overlay_rows.push((0, ok_rect));
    app.hits.overlay_rows.push((1, cancel_rect));

    let col = (p.input.cursor - skip) as u16 + 1;
    f.set_cursor_position((inner.x + col.min(inner.width.saturating_sub(1)), inner.y));
}

fn draw_confirm(f: &mut Frame, app: &mut App, area: Rect) {
    let Overlay::Confirm(confirm) = &app.overlay else {
        return;
    };
    let (title, body, buttons): (&str, String, &[(&str, u8, bool)]) = match confirm {
        Confirm::Unsaved { .. } => (
            "Unsaved changes",
            format!("Save changes to \"{}\" before closing?", app.doc().title()),
            &[
                (" save ", 0, false),
                (" discard ", 1, true),
                (" cancel ", 2, false),
            ],
        ),
        Confirm::Overwrite { path, .. } => (
            "File exists",
            format!("{} already exists. Replace it?", path.display()),
            &[(" replace ", 0, true), (" cancel ", 1, false)],
        ),
        Confirm::ChangedOnDisk { .. } => (
            "File changed on disk",
            format!(
                "\"{}\" was modified by another program since it was opened. Overwrite it?",
                app.doc().title()
            ),
            &[(" overwrite ", 0, true), (" cancel ", 1, false)],
        ),
    };
    dim_backdrop(f, area);
    let w = area.width.saturating_sub(4).clamp(36, 64);
    let rect = centered(area, w, 6);
    clear_box(f, rect);
    let block = danger_block(title);
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    app.hits.overlay = rect;
    f.render_widget(
        Paragraph::new(body)
            .wrap(Wrap { trim: true })
            .style(Style::new().fg(text_primary())),
        Rect::new(
            inner.x + 1,
            inner.y,
            inner.width.saturating_sub(2),
            inner.height.saturating_sub(2),
        ),
    );
    let by = inner.bottom().saturating_sub(1);
    let mut x = inner.x + 1;
    for (label, id, danger) in buttons {
        let style = match (*id, buttons.len()) {
            (0, 3) => accept_style(false), // save
            (1, 3) => accept_style(true),  // discard
            (2, _) => cancel_style(),
            (0, _) => accept_style(*danger),
            _ => cancel_style(),
        };
        let rect = Rect::new(x, by, label.len() as u16, 1);
        draw_button(f, rect, label, style);
        app.hits.overlay_rows.push((*id, rect));
        x = rect.right() + 2;
    }
}

fn draw_message(f: &mut Frame, app: &mut App, area: Rect) {
    let Overlay::Message(message) = &app.overlay else {
        return;
    };
    dim_backdrop(f, area);
    let w = area.width.saturating_sub(4).clamp(30, 70);
    let rect = centered(area, w, 7);
    clear_box(f, rect);
    let block = danger_block("Error");
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    app.hits.overlay = rect;
    f.render_widget(
        Paragraph::new(message.clone())
            .wrap(Wrap { trim: true })
            .style(Style::new().fg(text_primary())),
        Rect::new(
            inner.x + 1,
            inner.y,
            inner.width.saturating_sub(2),
            inner.height.saturating_sub(2),
        ),
    );
    let ok = " dismiss ";
    let ok_rect = Rect::new(
        inner.x + 1,
        inner.bottom().saturating_sub(1),
        ok.len() as u16,
        1,
    );
    draw_button(f, ok_rect, ok, soft_chip_style());
    app.hits.overlay_rows.push((0, ok_rect));
}

fn draw_help(f: &mut Frame, app: &mut App, area: Rect) {
    const SECTIONS: &[(&str, &[(&str, &str)])] = &[
        (
            "Files",
            &[
                ("Ctrl+N / Ctrl+O", "New / open document"),
                ("Ctrl+S", "Save"),
                ("Ctrl+Shift+S or F12", "Save as"),
                ("Ctrl+W", "Close document"),
                ("Click × / +", "Close tab / new tab"),
                ("Ctrl+Q", "Quit"),
            ],
        ),
        (
            "Edit",
            &[
                ("Ctrl+Z / Y", "Undo / redo"),
                ("Ctrl+C / X / V", "Copy / cut / paste"),
                ("Ctrl+A", "Select all"),
                ("Shift+arrows", "Extend selection"),
            ],
        ),
        (
            "Find & view",
            &[
                ("Ctrl+F", "Find (click Aa / ‹ › / ×)"),
                ("F3 / Shift+F3", "Find next / previous"),
                ("Ctrl+G", "Go to line"),
                ("Ctrl+L", "Toggle live / syntax highlighting"),
            ],
        ),
        (
            "Mouse",
            &[
                ("Click / drag", "Place cursor and select"),
                ("Double / triple-click", "Select word / line"),
                ("Wheel", "Scroll editor"),
                ("Shift+drag", "Terminal selection (when captured)"),
            ],
        ),
    ];
    dim_backdrop(f, area);
    let rows: usize = SECTIONS.iter().map(|(_, r)| r.len() + 2).sum::<usize>() + 1;
    let key_w = SECTIONS
        .iter()
        .flat_map(|(_, rows)| rows.iter().map(|(k, _)| k.chars().count()))
        .max()
        .unwrap_or(0);
    let w = area.width.saturating_sub(4).min(key_w as u16 + 48);
    let h = (rows as u16 + 2).min(area.height.saturating_sub(2));
    let rect = centered(area, w, h);
    clear_box(f, rect);
    let block = overlay_block("Help", "esc or click outside to close");
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    app.hits.overlay = rect;

    let mut lines: Vec<Line> = Vec::new();
    for (section, rows) in SECTIONS {
        lines.push(Line::from(Span::styled(
            format!(" {section}"),
            Style::new().fg(accent()).add_modifier(Modifier::BOLD),
        )));
        for (k, d) in *rows {
            lines.push(Line::from(vec![
                Span::styled(format!(" {k:<key_w$}  "), Style::new().fg(accent())),
                Span::styled((*d).to_owned(), Style::new().fg(text_primary())),
            ]));
        }
        lines.push(Line::from(""));
    }
    f.render_widget(Paragraph::new(lines), inner);
}
