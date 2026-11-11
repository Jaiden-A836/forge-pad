//! Turns key and mouse input into edits and cursor movement on a [`Document`], layering a
//! modeless selection model (shift-arrows, replace-on-type) over edtui's emacs keymap.

use edtui::{EditorEventHandler, EditorMode, Index2};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::document::Document;
use crate::text_ops;

/// Lines moved per mouse-wheel notch.
const WHEEL_LINES: usize = 3;

pub fn new_handler() -> EditorEventHandler {
    EditorEventHandler::emacs_mode()
}

fn is_navigation(code: KeyCode) -> bool {
    matches!(
        code,
        KeyCode::Left
            | KeyCode::Right
            | KeyCode::Up
            | KeyCode::Down
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::PageUp
            | KeyCode::PageDown
    )
}

impl Document {
    /// Feeds a key to edtui with the editor held in insert mode and no stale selection.
    fn feed(&mut self, handler: &mut EditorEventHandler, key: KeyEvent) {
        self.editor.selection = None;
        self.editor.mode = EditorMode::Insert;
        handler.on_key_event(key, &mut self.editor);
        self.editor.mode = EditorMode::Insert;
        self.editor.selection = None;
    }

    /// Handles one editing key. Returns `true` when the text may have changed.
    pub fn handle_key(&mut self, handler: &mut EditorEventHandler, key: KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);

        // AltGr is reported as Ctrl+Alt on some platforms; it produces a plain character.
        if let (true, true, KeyCode::Char(c)) = (ctrl, alt, key.code) {
            self.typing_run = None;
            self.insert_text(&c.to_string());
            return true;
        }

        if is_navigation(key.code) || (ctrl && matches!(key.code, KeyCode::Home | KeyCode::End)) {
            self.navigate(handler, key, shift);
            return false;
        }

        self.edit_key(handler, key, ctrl || alt)
    }

    /// Non-navigation keys. Consecutive typed characters up to the next whitespace form a
    /// single undo step, as does typing over a selection.
    fn edit_key(
        &mut self,
        handler: &mut EditorEventHandler,
        key: KeyEvent,
        modified: bool,
    ) -> bool {
        let typed = match key.code {
            KeyCode::Char(c) if !modified => Some(c),
            _ => None,
        };
        let previous_run = self.typing_run.take();
        match key.code {
            KeyCode::Esc => {
                self.anchor = None;
                return false;
            }
            KeyCode::Backspace | KeyCode::Delete if self.selection_range().is_some() => {
                self.delete_selection();
                return true;
            }
            KeyCode::Char(_) | KeyCode::Enter | KeyCode::Tab if !modified => {
                let text = match key.code {
                    KeyCode::Char(c) => c.to_string(),
                    KeyCode::Enter => "\n".to_owned(),
                    _ => "\t".to_owned(),
                };
                let replaced = self.delete_selection();
                let continuing = !replaced
                    && typed.is_some()
                    && previous_run.is_some_and(|p| !p.is_whitespace());
                if !replaced && !continuing {
                    self.editor.checkpoint();
                }
                let at = self.editor.cursor;
                self.editor.cursor = text_ops::insert(&mut self.editor.lines, at, &text);
                self.typing_run = typed;
                // Typing never rehashes the text, so it stays instant on very large files.
                self.modified = true;
                return true;
            }
            _ => self.anchor = None,
        }
        self.feed(handler, key);
        self.refresh_modified();
        true
    }

    fn navigate(&mut self, handler: &mut EditorEventHandler, key: KeyEvent, extend: bool) {
        self.typing_run = None;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let plain = !ctrl && !key.modifiers.contains(KeyModifiers::ALT);
        if !extend {
            if let Some((s, e)) = self.selection_range() {
                if plain && key.code == KeyCode::Left {
                    self.editor.cursor = s;
                    self.anchor = None;
                    return;
                }
                if plain && key.code == KeyCode::Right {
                    self.editor.cursor = e;
                    self.anchor = None;
                    return;
                }
            }
            self.anchor = None;
        } else if self.anchor.is_none() {
            self.anchor = Some(self.editor.cursor);
        }
        let mut plain_key = key;
        plain_key.modifiers.remove(KeyModifiers::SHIFT);
        match (key.code, ctrl) {
            (KeyCode::Home, true) => self.editor.cursor = Index2::new(0, 0),
            (KeyCode::End, true) => self.editor.cursor = text_ops::end_of_text(&self.editor.lines),
            _ => self.feed(handler, plain_key),
        }
        self.editor.cursor = text_ops::clamp(&self.editor.lines, self.editor.cursor);
        if self.anchor == Some(self.editor.cursor) {
            self.anchor = None;
        }
    }

    // ---- mouse --------------------------------------------------------------------

    pub fn mouse_press(&mut self, col: u16, row: u16) -> bool {
        self.typing_run = None;
        let Some(pos) = self.editor.index_at_screen(col, row) else {
            return false;
        };
        self.editor.clear_preferred_visual_col();
        self.editor.cursor = pos;
        self.anchor = Some(pos);
        true
    }

    pub fn mouse_drag(&mut self, col: u16, row: u16) {
        if let Some(pos) = self.editor.index_at_screen(col, row) {
            self.editor.cursor = pos;
        }
    }

    pub fn mouse_release(&mut self) {
        if self.anchor == Some(self.editor.cursor) {
            self.anchor = None;
        }
    }

    pub fn wheel(&mut self, down: bool) {
        let last = text_ops::last_row(&self.editor.lines);
        let c = self.editor.cursor;
        let row = if down {
            (c.row + WHEEL_LINES).min(last)
        } else {
            c.row.saturating_sub(WHEEL_LINES)
        };
        self.editor.cursor =
            Index2::new(row, c.col.min(text_ops::row_len(&self.editor.lines, row)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    fn type_str(doc: &mut Document, h: &mut EditorEventHandler, s: &str) {
        for c in s.chars() {
            let code = if c == '\n' {
                KeyCode::Enter
            } else {
                KeyCode::Char(c)
            };
            doc.handle_key(h, key(code, KeyModifiers::NONE));
        }
    }

    #[test]
    fn typing_and_newlines_insert_text() {
        let mut d = Document::untitled(1);
        let mut h = new_handler();
        type_str(&mut d, &mut h, "héllo\nwörld 日本");
        assert_eq!(d.text(), "héllo\nwörld 日本");
        assert!(d.modified);
    }

    #[test]
    fn shift_arrows_select_and_typing_replaces() {
        let mut d = Document::untitled(1);
        let mut h = new_handler();
        type_str(&mut d, &mut h, "hello world");
        for _ in 0..5 {
            d.handle_key(&mut h, key(KeyCode::Left, KeyModifiers::SHIFT));
        }
        assert_eq!(d.selected_text().as_deref(), Some("world"));
        type_str(&mut d, &mut h, "there");
        assert_eq!(d.text(), "hello there");
        assert!(d.selection_range().is_none());
    }

    #[test]
    fn backspace_deletes_selection_only() {
        let mut d = Document::untitled(1);
        let mut h = new_handler();
        type_str(&mut d, &mut h, "abcdef");
        d.handle_key(&mut h, key(KeyCode::Left, KeyModifiers::SHIFT));
        d.handle_key(&mut h, key(KeyCode::Left, KeyModifiers::SHIFT));
        d.handle_key(&mut h, key(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(d.text(), "abcd");
    }

    #[test]
    fn word_and_line_navigation() {
        let mut d = Document::untitled(1);
        let mut h = new_handler();
        type_str(&mut d, &mut h, "one two three");
        d.handle_key(&mut h, key(KeyCode::Home, KeyModifiers::NONE));
        assert_eq!(d.cursor().col, 0);
        d.handle_key(&mut h, key(KeyCode::Right, KeyModifiers::CONTROL));
        assert!(
            d.cursor().col > 0 && d.cursor().col <= 4,
            "col {}",
            d.cursor().col
        );
        d.handle_key(&mut h, key(KeyCode::End, KeyModifiers::NONE));
        assert_eq!(d.cursor().col, 13);
        d.handle_key(&mut h, key(KeyCode::Left, KeyModifiers::CONTROL));
        assert_eq!(d.cursor().col, 8);
    }

    #[test]
    fn ctrl_home_end_and_selection_extension() {
        let mut d = Document::untitled(1);
        let mut h = new_handler();
        type_str(&mut d, &mut h, "a\nb\nc");
        d.handle_key(
            &mut h,
            key(KeyCode::Home, KeyModifiers::CONTROL | KeyModifiers::SHIFT),
        );
        assert_eq!(d.selected_text().as_deref(), Some("a\nb\nc"));
    }

    #[test]
    fn left_right_collapse_selection() {
        let mut d = Document::untitled(1);
        let mut h = new_handler();
        type_str(&mut d, &mut h, "abcd");
        d.select_all();
        d.handle_key(&mut h, key(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(d.cursor(), Index2::new(0, 0));
        assert!(d.selection_range().is_none());
    }

    #[test]
    fn typing_is_undone_word_by_word() {
        let mut d = Document::untitled(1);
        let mut h = new_handler();
        type_str(&mut d, &mut h, "hello world");
        d.undo();
        assert_eq!(d.text(), "hello ");
        d.undo();
        assert_eq!(d.text(), "");
        d.redo();
        d.redo();
        assert_eq!(d.text(), "hello world");
    }

    #[test]
    fn typing_over_selection_is_one_undo_step() {
        let mut d = Document::untitled(1);
        let mut h = new_handler();
        type_str(&mut d, &mut h, "abc");
        d.select_all();
        type_str(&mut d, &mut h, "xy");
        assert_eq!(d.text(), "xy");
        d.undo();
        assert_eq!(d.text(), "abc");
    }

    #[test]
    fn edit_after_undo_discards_redo_history() {
        let mut d = Document::untitled(1);
        let mut h = new_handler();
        type_str(&mut d, &mut h, "abc");
        d.undo();
        type_str(&mut d, &mut h, "x");
        d.redo();
        assert_eq!(d.text(), "x");
    }

    #[test]
    fn soft_wrap_up_down_moves_by_visual_row() {
        use ratatui::layout::Rect;

        let mut d = Document::untitled(1);
        let mut h = new_handler();
        // 20 chars; wrap width 10 → two visual rows on one logical line.
        type_str(&mut d, &mut h, "abcdefghijABCDEFGHIJ");
        d.editor.set_view_geometry(Rect::new(0, 0, 10, 5), true, 4);
        d.editor.cursor = Index2::new(0, 15);
        d.handle_key(&mut h, key(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(d.cursor().row, 0);
        assert!(d.cursor().col < 10, "col {}", d.cursor().col);
        d.handle_key(&mut h, key(KeyCode::Down, KeyModifiers::NONE));
        assert!(d.cursor().col >= 10, "col {}", d.cursor().col);
    }
}
