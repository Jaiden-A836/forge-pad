//! Key handling for modal overlays: prompts, confirmations, menus, help.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::menu::MENUS;
use super::{After, App, Confirm, LineInput, MenuState, Overlay, Prompt, PromptKind};
use crate::fileio;

impl App {
    pub fn open_prompt(&mut self, kind: PromptKind, after: After) {
        let dir_prefix = || {
            let base = self
                .doc()
                .path
                .as_ref()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .or_else(|| std::env::current_dir().ok());
            base.map(|d| format!("{}{}", d.display(), std::path::MAIN_SEPARATOR))
                .unwrap_or_default()
        };
        let initial = match kind {
            PromptKind::Open => dir_prefix(),
            PromptKind::SaveAs => self
                .doc()
                .path
                .as_ref()
                .map_or_else(dir_prefix, |p| p.display().to_string()),
            PromptKind::GotoLine => String::new(),
        };
        self.overlay = Overlay::Prompt(Prompt {
            kind,
            input: LineInput::with_text(initial),
            after,
            fresh: kind != PromptKind::GotoLine,
        });
    }

    pub fn open_menu(&mut self, top: usize) {
        self.overlay = Overlay::Menu(MenuState { top, item: 0 });
    }

    pub(super) fn prompt_key(&mut self, key: &KeyEvent) {
        let Overlay::Prompt(prompt) = &mut self.overlay else {
            return;
        };
        match key.code {
            KeyCode::Esc => self.cancel_flow(),
            KeyCode::Enter => {
                let text = prompt.input.text.clone();
                let (kind, after) = (prompt.kind, prompt.after);
                self.overlay = Overlay::None;
                self.submit_prompt(kind, &text, after);
            }
            KeyCode::Tab if prompt.kind != PromptKind::GotoLine => {
                if let Some(done) = fileio::complete_path(&prompt.input.text) {
                    prompt.input.set(done);
                }
            }
            _ => {
                let was_fresh = std::mem::take(&mut prompt.fresh);
                if was_fresh
                    && let KeyCode::Char('/' | '~' | '\\') = key.code
                    && !key.modifiers.contains(KeyModifiers::CONTROL)
                {
                    prompt.input.set(String::new());
                }
                prompt.input.handle_key(key);
            }
        }
    }

    pub(super) fn submit_prompt(&mut self, kind: PromptKind, text: &str, after: After) {
        match kind {
            PromptKind::Open => {
                let text = text.trim();
                if text.is_empty() {
                    return;
                }
                if let Err(e) = self.open_path(&fileio::resolve_user_path(text)) {
                    self.fail(format!("{e:#}"));
                }
            }
            PromptKind::SaveAs => self.submit_save_as(text, after),
            PromptKind::GotoLine => match text.trim().parse::<usize>() {
                Ok(n) if n > 0 => {
                    self.doc_mut().goto_line(n);
                    self.doc_mut().refresh_highlights();
                }
                _ => self.error("Enter a line number"),
            },
        }
    }

    pub(super) fn confirm_key(&mut self, key: &KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let choice = match key.code {
            KeyCode::Char(c) if !ctrl => c.to_ascii_lowercase(),
            KeyCode::Enter => 'y',
            KeyCode::Esc => 'c',
            _ => return,
        };
        let Overlay::Confirm(confirm) = std::mem::replace(&mut self.overlay, Overlay::None) else {
            return;
        };
        match (confirm, choice) {
            (Confirm::Unsaved { after }, 's' | 'y') => self.save_active(after),
            (Confirm::Unsaved { after }, 'd' | 'n') => {
                if after == After::Quit {
                    self.doc_mut().quit_discard = true;
                }
                self.finish(after);
            }
            (Confirm::Overwrite { path, after }, 'y' | 'o') => self.save_as(&path, after),
            (Confirm::ChangedOnDisk { after }, 'y' | 'o') => self.write_active(after),
            (Confirm::Unsaved { .. }, 'c') | (_, 'c' | 'n') => self.cancel_flow(),
            (confirm, _) => self.overlay = Overlay::Confirm(confirm),
        }
    }

    pub(super) fn menu_key(&mut self, key: &KeyEvent) {
        let Overlay::Menu(m) = &mut self.overlay else {
            return;
        };
        let count = MENUS[m.top].items.len();
        match key.code {
            KeyCode::Esc | KeyCode::F(10) => self.overlay = Overlay::None,
            KeyCode::Left => {
                *m = MenuState {
                    top: (m.top + MENUS.len() - 1) % MENUS.len(),
                    item: 0,
                }
            }
            KeyCode::Right => {
                *m = MenuState {
                    top: (m.top + 1) % MENUS.len(),
                    item: 0,
                }
            }
            KeyCode::Up => m.item = (m.item + count - 1) % count,
            KeyCode::Down => m.item = (m.item + 1) % count,
            KeyCode::Home => m.item = 0,
            KeyCode::End => m.item = count - 1,
            KeyCode::Enter => {
                let command = MENUS[m.top].items[m.item].command;
                self.overlay = Overlay::None;
                self.run_command(command);
            }
            _ => {}
        }
    }

    pub(super) fn dismiss_key(&mut self, key: &KeyEvent) {
        if matches!(
            key.code,
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::F(1)
        ) {
            self.overlay = Overlay::None;
        }
    }
}
