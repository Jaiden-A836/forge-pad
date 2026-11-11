//! Routing of key, paste and mouse events.

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Position;

use super::menu::MENUS;
use super::{After, App, Confirm, MenuState, Overlay};
use crate::keymap::{Command, command_for};

impl App {
    pub fn on_key(&mut self, key: KeyEvent) {
        match self.overlay {
            Overlay::Menu(_) => return self.menu_key(&key),
            Overlay::Prompt(_) => return self.prompt_key(&key),
            Overlay::Confirm(_) => return self.confirm_key(&key),
            Overlay::Help | Overlay::Message(_) => return self.dismiss_key(&key),
            Overlay::None => {}
        }
        if self.find.open && self.find.focused && self.find_key(&key) {
            return;
        }
        if let Some(command) = command_for(&key) {
            return self.run_command(command);
        }
        if key.code == KeyCode::Esc && self.find.open {
            return self.close_find();
        }
        self.find.focused = false;
        let handler = &mut self.handler;
        let live = self.docs[self.active].live;
        let changed = self.docs[self.active].handle_key(handler, key);
        if changed {
            self.find.refresh_origin(self.docs[self.active].cursor());
        }
        if changed || live {
            self.docs[self.active].refresh_highlights();
        }
    }

    pub fn on_paste(&mut self, text: &str) {
        self.paste_text(text);
    }

    pub fn on_mouse(&mut self, m: MouseEvent) {
        let pos = Position::new(m.column, m.row);
        match self.overlay {
            Overlay::Menu(_) => return self.menu_mouse(m, pos),
            Overlay::None => {}
            _ => return self.overlay_mouse(m, pos),
        }
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => self.left_press(pos),
            MouseEventKind::Drag(MouseButton::Left) => {
                if self.hits.editor.contains(pos) {
                    self.doc_mut().mouse_drag(m.column, m.row);
                    if self.doc().live {
                        self.doc_mut().refresh_highlights();
                    }
                }
            }
            MouseEventKind::Up(MouseButton::Left) => self.doc_mut().mouse_release(),
            // Horizontal scroll (trackpad / tilt wheel) over the tab strip.
            MouseEventKind::ScrollRight if self.hits.tabs_bar.contains(pos) => {
                self.scroll_tabs(1);
            }
            MouseEventKind::ScrollLeft if self.hits.tabs_bar.contains(pos) => {
                self.scroll_tabs(-1);
            }
            // Shift+vertical wheel is the usual mouse stand-in for horizontal scroll.
            MouseEventKind::ScrollDown
                if self.hits.tabs_bar.contains(pos)
                    && m.modifiers.contains(KeyModifiers::SHIFT) =>
            {
                self.scroll_tabs(1);
            }
            MouseEventKind::ScrollUp
                if self.hits.tabs_bar.contains(pos)
                    && m.modifiers.contains(KeyModifiers::SHIFT) =>
            {
                self.scroll_tabs(-1);
            }
            MouseEventKind::ScrollDown if self.hits.editor.contains(pos) => {
                self.doc_mut().wheel(true);
            }
            MouseEventKind::ScrollUp if self.hits.editor.contains(pos) => {
                self.doc_mut().wheel(false);
            }
            _ => {}
        }
    }

    /// Horizontal scroll over the tab strip: overflow jump when clipped, else prev/next.
    fn scroll_tabs(&mut self, dir: isize) {
        if dir > 0 {
            if let Some((i, _)) = self.hits.tab_overflow_right {
                self.switch_to(i);
            } else if !self.docs.is_empty() {
                self.switch_to((self.active + 1) % self.docs.len());
            }
        } else if let Some((i, _)) = self.hits.tab_overflow_left {
            self.switch_to(i);
        } else if !self.docs.is_empty() {
            self.switch_to((self.active + self.docs.len() - 1) % self.docs.len());
        }
    }

    fn left_press(&mut self, pos: Position) {
        // Priority: chrome controls before editor so clicks on bars don't move the caret.
        if let Some(i) = self.hits.menu_titles.iter().position(|r| r.contains(pos)) {
            self.open_menu(i);
            return;
        }
        if !self.hits.tab_close.is_empty() && self.hits.tab_close.contains(pos) {
            self.close_document(self.active);
            return;
        }
        if !self.hits.tab_new.is_empty() && self.hits.tab_new.contains(pos) {
            self.run_command(Command::New);
            return;
        }
        if let Some(&(i, r)) = self.hits.tab_overflow_left.as_ref()
            && r.contains(pos)
        {
            self.switch_to(i);
            return;
        }
        if let Some(&(i, r)) = self.hits.tab_overflow_right.as_ref()
            && r.contains(pos)
        {
            self.switch_to(i);
            return;
        }
        if let Some(&(i, _)) = self.hits.tabs.iter().find(|(_, r)| r.contains(pos)) {
            self.switch_to(i);
            return;
        }
        if self.find.open && self.find_mouse(pos) {
            return;
        }
        if !self.hits.status_rich.is_empty() && self.hits.status_rich.contains(pos) {
            self.toggle_rich();
            return;
        }
        if let Some(&(cmd, _)) = self.hits.hints.iter().find(|(_, r)| r.contains(pos)) {
            self.run_command(cmd);
            return;
        }
        if !self.hits.editor.contains(pos) {
            return;
        }
        self.find.focused = false;
        let clicks = self.register_click(pos.x, pos.y);
        if !self.doc_mut().mouse_press(pos.x, pos.y) {
            return;
        }
        let cursor = self.doc().cursor();
        match clicks {
            2 => self.doc_mut().select_word_at(cursor),
            3 => self.doc_mut().select_line(cursor.row),
            _ => {}
        }
        self.find.refresh_origin(self.doc().cursor());
        if self.doc().live {
            self.doc_mut().refresh_highlights();
        }
    }

    fn find_mouse(&mut self, pos: Position) -> bool {
        if !self.hits.find_close.is_empty() && self.hits.find_close.contains(pos) {
            self.close_find();
            return true;
        }
        if !self.hits.find_case.is_empty() && self.hits.find_case.contains(pos) {
            self.find.case_sensitive = !self.find.case_sensitive;
            let on = self.find.case_sensitive;
            self.info(if on {
                "Match case: on"
            } else {
                "Match case: off"
            });
            self.find_update();
            return true;
        }
        if !self.hits.find_prev.is_empty() && self.hits.find_prev.contains(pos) {
            self.find_step(false);
            return true;
        }
        if !self.hits.find_next.is_empty() && self.hits.find_next.contains(pos) {
            self.find_step(true);
            return true;
        }
        if !self.hits.find_bar.is_empty() && self.hits.find_bar.contains(pos) {
            self.find.focused = true;
            return true;
        }
        false
    }

    fn menu_mouse(&mut self, m: MouseEvent, pos: Position) {
        match m.kind {
            MouseEventKind::Moved => {
                if let Some(i) = self.hits.menu_items.iter().position(|r| r.contains(pos))
                    && let Overlay::Menu(state) = &mut self.overlay
                {
                    state.item = i;
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(i) = self.hits.menu_titles.iter().position(|r| r.contains(pos)) {
                    self.overlay = Overlay::Menu(MenuState { top: i, item: 0 });
                    return;
                }
                if let Some(i) = self.hits.menu_items.iter().position(|r| r.contains(pos)) {
                    let Overlay::Menu(state) = self.overlay else {
                        return;
                    };
                    let command = MENUS[state.top].items[i].command;
                    self.overlay = Overlay::None;
                    self.run_command(command);
                    return;
                }
                self.overlay = Overlay::None;
            }
            _ => {}
        }
    }

    fn overlay_mouse(&mut self, m: MouseEvent, pos: Position) {
        if !matches!(m.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        if let Some(&(id, _)) = self.hits.overlay_rows.iter().find(|(_, r)| r.contains(pos)) {
            self.overlay_click(id);
            return;
        }
        // Click outside dismisses help/message and cancels prompts/confirms.
        if !self.hits.overlay.contains(pos) {
            match self.overlay {
                Overlay::Help | Overlay::Message(_) => self.overlay = Overlay::None,
                Overlay::Prompt(_) | Overlay::Confirm(_) => self.cancel_flow(),
                _ => {}
            }
        }
    }

    fn overlay_click(&mut self, id: u8) {
        match std::mem::replace(&mut self.overlay, Overlay::None) {
            Overlay::Help | Overlay::Message(_) => {}
            Overlay::Prompt(p) => match id {
                0 => {
                    let text = p.input.text.clone();
                    self.submit_prompt(p.kind, &text, p.after);
                }
                _ => self.cancel_flow(),
            },
            Overlay::Confirm(confirm) => match (confirm, id) {
                (Confirm::Unsaved { after }, 0) => self.save_active(after),
                (Confirm::Unsaved { after }, 1) => {
                    if after == After::Quit {
                        self.doc_mut().quit_discard = true;
                    }
                    self.finish(after);
                }
                (Confirm::Overwrite { path, after }, 0) => self.save_as(&path, after),
                (Confirm::ChangedOnDisk { after }, 0) => self.write_active(after),
                _ => self.cancel_flow(),
            },
            other => self.overlay = other,
        }
    }
}
