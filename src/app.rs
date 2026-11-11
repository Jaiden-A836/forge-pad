//! Application state and lifecycle: open documents, overlays, and the event loop.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use edtui::EditorEventHandler;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::layout::Rect;

use crate::clipboard::Clipboard;
use crate::config::Config;
use crate::document::Document;
use crate::editing;
use crate::fileio;

mod commands;
mod find;
mod input;
mod line_input;
pub mod menu;
mod overlays;
#[cfg(test)]
mod tests;

pub use find::Find;
pub use line_input::LineInput;

const STATUS_TTL: Duration = Duration::from_secs(4);
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Error,
}

pub struct Status {
    pub text: String,
    pub kind: StatusKind,
    until: Instant,
}

/// What to do once a save or confirmation finishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    Nothing,
    CloseDocument,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    Open,
    SaveAs,
    GotoLine,
}

pub struct Prompt {
    pub kind: PromptKind,
    pub input: LineInput,
    pub after: After,
    /// Prefilled text not yet edited; typing a root path (`/`, `~`) replaces it.
    pub fresh: bool,
}

pub enum Confirm {
    /// Save / discard / cancel for a document with unsaved changes.
    Unsaved { after: After },
    /// The Save As target already exists.
    Overwrite { path: PathBuf, after: After },
    /// The file was modified by something else since it was loaded.
    ChangedOnDisk { after: After },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuState {
    pub top: usize,
    pub item: usize,
}

pub enum Overlay {
    None,
    Prompt(Prompt),
    Confirm(Confirm),
    Menu(MenuState),
    Help,
    Message(String),
}

/// Screen regions recorded while drawing, used to route mouse input.
#[derive(Default)]
pub struct Hits {
    pub menu_titles: Vec<Rect>,
    pub menu_items: Vec<Rect>,
    pub dropdown: Rect,
    /// Visible tabs as `(document index, body rect)` — close `×` is separate.
    pub tabs: Vec<(usize, Rect)>,
    pub tab_close: Rect,
    pub tab_new: Rect,
    /// Overflow chevrons: `(document index to activate, hit rect)`.
    pub tab_overflow_left: Option<(usize, Rect)>,
    pub tab_overflow_right: Option<(usize, Rect)>,
    /// Full tab strip (for hover wheel scrolling).
    pub tabs_bar: Rect,
    pub editor: Rect,
    pub find_bar: Rect,
    pub find_case: Rect,
    pub find_prev: Rect,
    pub find_next: Rect,
    pub find_close: Rect,
    pub status_rich: Rect,
    pub hints: Vec<(crate::keymap::Command, Rect)>,
    pub overlay: Rect,
    /// Overlay footer/action rows: `(id, rect)`.
    pub overlay_rows: Vec<(u8, Rect)>,
}

pub struct App {
    pub cfg: Config,
    pub docs: Vec<Document>,
    pub active: usize,
    pub overlay: Overlay,
    pub find: Find,
    pub status: Option<Status>,
    pub hits: Hits,
    pub quit: bool,
    clipboard: Clipboard,
    handler: EditorEventHandler,
    next_untitled: usize,
    last_click: Option<(Instant, u16, u16, u8)>,
    terminate: Arc<AtomicBool>,
}

impl App {
    /// Builds the app with `files` opened. Files that cannot be opened are reported in the
    /// returned list and skipped.
    pub fn new(cfg: Config, files: &[PathBuf], clipboard: Clipboard) -> (App, Vec<String>) {
        let mut app = App {
            cfg,
            docs: Vec::new(),
            active: 0,
            overlay: Overlay::None,
            find: Find::default(),
            status: None,
            hits: Hits::default(),
            quit: false,
            clipboard,
            handler: editing::new_handler(),
            next_untitled: 1,
            last_click: None,
            terminate: Arc::new(AtomicBool::new(false)),
        };
        let mut errors = Vec::new();
        for f in files {
            if let Err(e) = app.open_path(f) {
                errors.push(format!("{e:#}"));
            }
        }
        if app.docs.is_empty() {
            app.push_untitled();
        }
        app.active = 0;
        (app, errors)
    }

    pub fn doc(&self) -> &Document {
        &self.docs[self.active]
    }

    pub fn doc_mut(&mut self) -> &mut Document {
        &mut self.docs[self.active]
    }

    pub fn set_status(&mut self, kind: StatusKind, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            kind,
            until: Instant::now() + STATUS_TTL,
        });
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.set_status(StatusKind::Info, text);
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.set_status(StatusKind::Error, text);
    }

    /// Reports a failure that needs to be read in full, such as an I/O error.
    pub fn fail(&mut self, text: impl Into<String>) {
        self.overlay = Overlay::Message(text.into());
    }

    // ---- documents ----------------------------------------------------------------

    fn push_untitled(&mut self) {
        let mut doc = Document::untitled(self.next_untitled);
        doc.live = self.cfg.editor.rich;
        doc.refresh_highlights();
        self.next_untitled += 1;
        self.docs.push(doc);
        self.active = self.docs.len() - 1;
    }

    /// Opens `path` in a new document, or switches to it when it is already open.
    pub fn open_path(&mut self, path: &Path) -> Result<()> {
        let path = fileio::resolve_user_path(&path.to_string_lossy());
        let canonical = std::fs::canonicalize(&path).unwrap_or(path);
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.path.as_deref() == Some(canonical.as_path()))
        {
            self.active = i;
            return Ok(());
        }
        let mut doc = Document::open(&canonical)?;
        doc.live = self.cfg.editor.rich;
        doc.refresh_highlights();
        if let Some(note) = doc.load_notice.take() {
            self.info(note);
        }
        if self.docs.len() == 1 && self.docs[0].is_pristine_blank() {
            self.docs[0] = doc;
            self.active = 0;
        } else {
            self.docs.push(doc);
            self.active = self.docs.len() - 1;
        }
        self.find.refresh_origin(self.docs[self.active].cursor());
        Ok(())
    }

    /// Drops the active document; a blank one replaces the last.
    fn remove_active(&mut self) {
        self.docs.remove(self.active);
        if self.docs.is_empty() {
            self.push_untitled();
        } else {
            self.active = self.active.min(self.docs.len() - 1);
        }
    }

    pub fn switch_to(&mut self, index: usize) {
        if index < self.docs.len() {
            self.active = index;
            self.find.refresh_origin(self.doc().cursor());
            self.doc_mut().refresh_highlights();
        }
    }

    // ---- flows that end a document's life -------------------------------------------

    pub fn close_active(&mut self) {
        if self.doc().modified {
            self.overlay = Overlay::Confirm(Confirm::Unsaved {
                after: After::CloseDocument,
            });
        } else {
            self.remove_active();
        }
    }

    /// Activates `index` then closes it (used by the tab `×` control).
    pub fn close_document(&mut self, index: usize) {
        if index >= self.docs.len() {
            return;
        }
        self.switch_to(index);
        self.close_active();
    }

    /// Asks about each document with unsaved changes in turn, then quits.
    pub fn request_quit(&mut self) {
        match self.docs.iter().position(|d| d.modified && !d.quit_discard) {
            Some(i) => {
                self.active = i;
                self.overlay = Overlay::Confirm(Confirm::Unsaved { after: After::Quit });
            }
            None => self.quit = true,
        }
    }

    pub fn cancel_flow(&mut self) {
        for d in &mut self.docs {
            d.quit_discard = false;
        }
        self.overlay = Overlay::None;
    }

    pub fn finish(&mut self, after: After) {
        match after {
            After::Nothing => {}
            After::CloseDocument => self.remove_active(),
            After::Quit => self.request_quit(),
        }
    }

    // ---- saving -------------------------------------------------------------------

    pub fn save_active(&mut self, after: After) {
        if self.doc().path.is_none() {
            self.open_prompt(PromptKind::SaveAs, after);
        } else if self.doc().changed_on_disk() {
            self.overlay = Overlay::Confirm(Confirm::ChangedOnDisk { after });
        } else {
            self.write_active(after);
        }
    }

    pub fn write_active(&mut self, after: After) {
        match self.doc_mut().save() {
            Ok(()) => {
                let title = self.doc().title();
                self.info(format!("Saved {title}"));
                self.finish(after);
            }
            Err(e) => {
                self.cancel_flow();
                self.fail(format!("{e:#}"));
            }
        }
    }

    pub fn submit_save_as(&mut self, input: &str, after: After) {
        let text = input.trim();
        if text.is_empty() {
            return;
        }
        let path = fileio::resolve_user_path(text);
        if path.is_dir() {
            self.fail(format!("{} is a directory", path.display()));
            return;
        }
        let same = std::fs::canonicalize(&path).ok() == self.doc().path.clone();
        if path.exists() && !same {
            self.overlay = Overlay::Confirm(Confirm::Overwrite { path, after });
        } else {
            self.save_as(&path, after);
        }
    }

    pub fn save_as(&mut self, path: &Path, after: After) {
        match self.doc_mut().save_as(path) {
            Ok(converted) => {
                if let Ok(c) = std::fs::canonicalize(path) {
                    self.doc_mut().set_path(c);
                }
                let title = self.doc().title();
                self.info(if converted {
                    format!("Saved {title} as UTF-8 (the original encoding could not hold all characters)")
                } else {
                    format!("Saved {title}")
                });
                self.finish(after);
            }
            Err(e) => {
                self.cancel_flow();
                self.fail(format!("{e:#}"));
            }
        }
    }

    // ---- loop ---------------------------------------------------------------------

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        #[cfg(unix)]
        for sig in [
            signal_hook::consts::SIGTERM,
            signal_hook::consts::SIGHUP,
            signal_hook::consts::SIGINT,
        ] {
            signal_hook::flag::register(sig, Arc::clone(&self.terminate))?;
        }
        spawn_hangup_watchdog();
        let mut redraw = true;
        loop {
            if redraw {
                terminal.draw(|f| crate::ui::draw(f, self))?;
                redraw = false;
            }
            if self.quit || self.terminate.load(Ordering::Relaxed) {
                return Ok(());
            }
            if event::poll(POLL_INTERVAL)? {
                loop {
                    self.handle_event(event::read()?);
                    redraw = true;
                    if !event::poll(Duration::ZERO)? {
                        break;
                    }
                }
            }
            if self
                .status
                .as_ref()
                .is_some_and(|s| s.until <= Instant::now())
            {
                self.status = None;
                redraw = true;
            }
        }
    }

    pub fn handle_event(&mut self, event: Event) {
        match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => self.on_key(k),
            Event::Mouse(m) => self.on_mouse(m),
            Event::Paste(text) => self.on_paste(&text),
            _ => {}
        }
    }

    /// Click count for a left press at `(col, row)`: 1 single, 2 double, 3 triple.
    fn register_click(&mut self, col: u16, row: u16) -> u8 {
        let now = Instant::now();
        let count = match self.last_click {
            Some((t, c, r, n)) if c == col && r == row && now - t < DOUBLE_CLICK => n % 3 + 1,
            _ => 1,
        };
        self.last_click = Some((now, col, row, count));
        count
    }
}

/// crossterm's `poll` spins forever once the terminal has gone away (closed window, killed
/// multiplexer) instead of returning an error, so a watchdog notices the hang-up and exits.
fn spawn_hangup_watchdog() {
    let _ = std::thread::Builder::new()
        .name("tty-watchdog".into())
        .spawn(|| {
            loop {
                std::thread::sleep(Duration::from_millis(500));
                if terminal_is_gone() {
                    std::process::exit(1);
                }
            }
        });
}

#[cfg(unix)]
fn terminal_is_gone() -> bool {
    // SAFETY: `termios` is plain data and `tcgetattr` only writes into it.
    let mut attrs = unsafe { std::mem::zeroed::<libc::termios>() };
    unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut attrs) != 0 }
}

#[cfg(not(unix))]
fn terminal_is_gone() -> bool {
    false
}
