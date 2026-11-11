//! Execution of global commands.

use super::{After, App, Overlay, PromptKind};
use crate::highlight::Language;
use crate::keymap::Command;

impl App {
    pub fn run_command(&mut self, command: Command) {
        match command {
            Command::New => {
                self.push_untitled();
                self.close_find();
            }
            Command::Open => self.open_prompt(PromptKind::Open, After::Nothing),
            Command::Save => self.save_active(After::Nothing),
            Command::SaveAs => self.open_prompt(PromptKind::SaveAs, After::Nothing),
            Command::Close => self.close_active(),
            Command::Quit => self.request_quit(),
            Command::Undo => {
                self.doc_mut().undo();
                self.doc_mut().refresh_highlights();
            }
            Command::Redo => {
                self.doc_mut().redo();
                self.doc_mut().refresh_highlights();
            }
            Command::Copy => self.copy_selection(),
            Command::Cut => self.cut_selection(),
            Command::Paste => self.paste_clipboard(),
            Command::SelectAll => {
                self.find.focused = false;
                self.doc_mut().select_all();
            }
            Command::Find => self.open_find(),
            Command::FindNext => self.find_step(true),
            Command::FindPrevious => self.find_step(false),
            Command::GotoLine => self.open_prompt(PromptKind::GotoLine, After::Nothing),
            Command::NextDocument => self.switch_to((self.active + 1) % self.docs.len()),
            Command::PreviousDocument => {
                self.switch_to((self.active + self.docs.len() - 1) % self.docs.len());
            }
            Command::Menu => self.open_menu(0),
            Command::Help => self.overlay = Overlay::Help,
            Command::ToggleRich => self.toggle_rich(),
        }
    }

    pub fn toggle_rich(&mut self) {
        let doc = self.doc_mut();
        doc.live = !doc.live;
        let language = doc.language;
        let live = doc.live;
        doc.refresh_highlights();
        let msg = match (language, live) {
            (Language::Markdown, true) => "live preview",
            (Language::Markdown, false) => "source",
            (Language::Code(_), true) => "syntax on",
            (Language::Code(_), false) => "plain",
            (Language::Plain, true) => "rich on",
            (Language::Plain, false) => "rich off",
        };
        self.info(msg);
    }

    fn copy_selection(&mut self) {
        match self.doc().selected_text() {
            Some(text) => {
                self.clipboard.set(&text);
                self.info("Copied");
            }
            None => self.info("Nothing selected"),
        }
    }

    fn cut_selection(&mut self) {
        match self.doc().selected_text() {
            Some(text) => {
                self.clipboard.set(&text);
                self.doc_mut().delete_selection();
                self.doc_mut().refresh_highlights();
                self.info("Cut");
            }
            None => self.info("Nothing selected"),
        }
    }

    fn paste_clipboard(&mut self) {
        let text = self.clipboard.get();
        if text.is_empty() {
            self.info("Clipboard is empty");
            return;
        }
        self.paste_text(&text);
    }

    /// Inserts pasted text into whichever input has focus.
    pub fn paste_text(&mut self, text: &str) {
        match &mut self.overlay {
            Overlay::Prompt(p) => p.input.insert_str(text),
            Overlay::None if self.find.open && self.find.focused => {
                self.find.input.insert_str(text);
                self.find_update();
            }
            Overlay::None => {
                self.doc_mut().insert_text(text);
                self.doc_mut().refresh_highlights();
            }
            _ => {}
        }
    }
}
