//! Routing of key, paste and mouse events.

use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

use super::menu::MENUS;
use super::{App, MenuState, Overlay};
use crate::keymap::command_for;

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
            _ => return,
        }
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => self.left_press(pos),
            MouseEventKind::Drag(MouseButton::Left) => {
                self.doc_mut().mouse_drag(m.column, m.row);
                if self.doc().live {
                    self.doc_mut().refresh_highlights();
                }
            }
            MouseEventKind::Up(MouseButton::Left) => self.doc_mut().mouse_release(),
            MouseEventKind::ScrollDown if self.hits.editor.contains(pos) => {
                self.doc_mut().wheel(true);
            }
            MouseEventKind::ScrollUp if self.hits.editor.contains(pos) => {
                self.doc_mut().wheel(false);
            }
            _ => {}
        }
    }

    fn left_press(&mut self, pos: Position) {
        if let Some(i) = self.hits.menu_titles.iter().position(|r| r.contains(pos)) {
            self.open_menu(i);
            return;
        }
        if let Some(i) = self.hits.tabs.iter().position(|r| r.contains(pos)) {
            self.switch_to(i);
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

    fn menu_mouse(&mut self, m: MouseEvent, pos: Position) {
        if !matches!(m.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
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
}
