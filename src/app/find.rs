//! Find bar state and the operations that move through matches.

use edtui::Index2;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{App, LineInput};
use crate::search;

#[derive(Default)]
pub struct Find {
    pub open: bool,
    /// Keyboard input goes to the find bar rather than the document.
    pub focused: bool,
    pub input: LineInput,
    pub case_sensitive: bool,
    /// Where an incremental search starts from.
    origin: Index2,
}

impl Find {
    pub fn refresh_origin(&mut self, pos: Index2) {
        self.origin = pos;
    }
}

impl App {
    pub fn open_find(&mut self) {
        let doc = self.doc();
        let seed = doc
            .selected_text()
            .filter(|t| !t.contains('\n') && t.len() < 200);
        let origin = doc.selection_range().map_or(doc.cursor(), |(s, _)| s);
        self.find.open = true;
        self.find.focused = true;
        self.find.origin = origin;
        if let Some(text) = seed {
            self.find.input.set(text);
        } else {
            self.find.input.end();
        }
        if !self.find.input.text.is_empty() {
            self.find_update();
        }
    }

    pub fn close_find(&mut self) {
        self.find.open = false;
        self.find.focused = false;
    }

    /// Re-runs the search from the incremental origin after the query changed.
    pub fn find_update(&mut self) {
        let query = self.find.input.text.clone();
        let case = self.find.case_sensitive;
        let origin = self.find.origin;
        let found = search::find_from(&self.doc().editor.lines, &query, origin, true, case);
        self.select_match(found, &query);
    }

    /// Jumps to the next or previous match relative to the selection or cursor.
    pub fn find_step(&mut self, forward: bool) {
        let query = self.find.input.text.clone();
        if query.is_empty() {
            self.open_find();
            return;
        }
        let case = self.find.case_sensitive;
        let doc = self.doc();
        let from = match (doc.selection_range(), forward) {
            (Some((_, e)), true) => e,
            (Some((s, _)), false) => s,
            (None, _) => doc.cursor(),
        };
        let found = search::find_from(&doc.editor.lines, &query, from, forward, case);
        self.select_match(found, &query);
        if let Some((s, _)) = self.doc().selection_range() {
            self.find.origin = s;
        }
    }

    fn select_match(&mut self, found: Option<search::Match>, query: &str) {
        match found {
            Some(m) => {
                let doc = self.doc_mut();
                doc.anchor = Some(m.start);
                doc.editor.cursor = m.end();
                doc.refresh_highlights();
            }
            None if query.is_empty() => {}
            None => self.error(format!("No matches for \"{query}\"")),
        }
    }

    /// Handles a key while the find bar has focus. Returns `false` for keys it ignores so
    /// global shortcuts still work.
    pub fn find_key(&mut self, key: &KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Esc => self.close_find(),
            KeyCode::Enter => self.find_step(!shift),
            KeyCode::Down | KeyCode::PageDown => self.find_step(true),
            KeyCode::Up | KeyCode::PageUp => self.find_step(false),
            KeyCode::Char('c') if alt && !ctrl => {
                self.find.case_sensitive = !self.find.case_sensitive;
                let on = self.find.case_sensitive;
                self.info(if on {
                    "Match case: on"
                } else {
                    "Match case: off"
                });
                self.find_update();
            }
            KeyCode::Char(c) if ctrl && !matches!(c.to_ascii_lowercase(), 'a' | 'e' | 'u') => {
                return false;
            }
            KeyCode::Char(_)
            | KeyCode::Backspace
            | KeyCode::Delete
            | KeyCode::Left
            | KeyCode::Right
            | KeyCode::Home
            | KeyCode::End => {
                if self.find.input.handle_key(key) {
                    self.find_update();
                }
            }
            KeyCode::Tab => self.find.focused = false,
            _ => return false,
        }
        true
    }
}
