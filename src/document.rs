//! A single open document: text buffer, selection, undo history and file metadata.
//! Nothing here depends on rendering.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use edtui::clipboard::InternalClipboard;
use edtui::{EditorMode, EditorState, Highlight, Index2, Lines, Selection};
use encoding_rs::{Encoding, UTF_8};

use crate::encoding::{self, LineEnding};
use crate::fileio;
use crate::highlight::{self, Language};
use crate::text_ops;

pub struct Document {
    pub path: Option<PathBuf>,
    /// Number used in the title of a document that has no file yet.
    pub untitled: usize,
    pub editor: EditorState,
    /// The fixed end of the selection; the cursor is the moving end.
    pub anchor: Option<Index2>,
    pub encoding: &'static Encoding,
    pub bom: bool,
    pub line_ending: LineEnding,
    pub trailing_newline: bool,
    /// The file was empty when opened; it gets a final newline once text is added.
    empty_origin: bool,
    pub modified: bool,
    /// Text of the last load/save, as a cheap fingerprint, to detect "back to saved".
    saved_fingerprint: u64,
    disk_mtime: Option<SystemTime>,
    /// One-off message produced while loading (for example mixed line endings).
    pub load_notice: Option<String>,
    /// The user chose to discard this document's changes while quitting.
    pub quit_discard: bool,
    /// Last character typed in the current run of typing; the run is one undo step.
    pub(crate) typing_run: Option<char>,
    /// Live markdown conceal / syntect on for known languages.
    pub live: bool,
    pub language: Language,
    /// Markdown rich styles recomputed by [`Self::refresh_highlights`].
    pub rich_highlights: Vec<Highlight>,
}

fn fingerprint(lines: &Lines) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for r in 0..lines.len() {
        for &c in text_ops::row(lines, r) {
            h = (h ^ u64::from(c)).wrapping_mul(0x0100_0000_01b3);
        }
        h = (h ^ 0x0a).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn new_editor(lines: Lines) -> EditorState {
    let mut editor = EditorState::new(lines);
    editor.mode = EditorMode::Insert;
    // The system clipboard is only touched by explicit copy/cut/paste commands.
    editor.set_clipboard(InternalClipboard::default());
    editor
}

impl Document {
    pub fn untitled(number: usize) -> Document {
        let lines = text_ops::from_str("");
        let fp = fingerprint(&lines);
        let mut doc = Document {
            path: None,
            untitled: number,
            editor: new_editor(lines),
            anchor: None,
            encoding: UTF_8,
            bom: false,
            line_ending: default_line_ending(),
            trailing_newline: true,
            empty_origin: false,
            modified: false,
            saved_fingerprint: fp,
            disk_mtime: None,
            load_notice: None,
            quit_discard: false,
            typing_run: None,
            live: true,
            language: Language::Plain,
            rich_highlights: Vec::new(),
        };
        doc.refresh_highlights();
        doc
    }

    /// Opens an existing file. A path that does not exist yet becomes an empty document that
    /// will create the file when saved.
    pub fn open(path: &Path) -> Result<Document> {
        if !path.exists()
            && path
                .parent()
                .is_none_or(|p| p.as_os_str().is_empty() || p.is_dir())
        {
            let mut doc = Document::untitled(0);
            doc.set_path(path.to_path_buf());
            doc.load_notice = Some("new file".into());
            return Ok(doc);
        }
        let file = fileio::read_file(path)?;
        let decoded =
            encoding::decode(&file.bytes).with_context(|| format!("{}", path.display()))?;
        let lines = text_ops::from_str(&decoded.text);
        let fp = fingerprint(&lines);
        let mut notice = None;
        if decoded.mixed_endings {
            notice = Some(format!(
                "mixed line endings; will be saved as {}",
                decoded.line_ending.label()
            ));
        }
        let mut doc = Document {
            path: Some(path.to_path_buf()),
            untitled: 0,
            editor: new_editor(lines),
            anchor: None,
            encoding: decoded.encoding,
            bom: decoded.bom,
            line_ending: decoded.line_ending,
            trailing_newline: decoded.trailing_newline,
            empty_origin: file.bytes.is_empty(),
            modified: false,
            saved_fingerprint: fp,
            disk_mtime: file.modified,
            load_notice: notice,
            quit_discard: false,
            typing_run: None,
            live: true,
            language: highlight::detect(Some(path)),
            rich_highlights: Vec::new(),
        };
        doc.refresh_highlights();
        Ok(doc)
    }

    /// Updates path-derived language and refreshes rich highlights.
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
        self.language = highlight::detect(self.path.as_deref());
        self.refresh_highlights();
    }

    /// Recomputes [`Self::rich_highlights`] from the buffer, language, and live flag.
    pub fn refresh_highlights(&mut self) {
        self.rich_highlights = highlight::compute(
            self.language,
            self.live,
            &self.editor.lines,
            self.editor.cursor.row,
        );
    }

    pub fn title(&self) -> String {
        match &self.path {
            Some(p) => p.file_name().map_or_else(
                || p.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
            None => format!("Untitled {}", self.untitled.max(1)),
        }
    }

    pub fn text(&self) -> String {
        text_ops::to_string(&self.editor.lines)
    }

    pub fn cursor(&self) -> Index2 {
        self.editor.cursor
    }

    /// True while the document is an untouched, never-saved blank page.
    pub fn is_pristine_blank(&self) -> bool {
        self.path.is_none()
            && !self.modified
            && self.editor.lines.len() == 1
            && text_ops::row_len(&self.editor.lines, 0) == 0
    }

    pub fn refresh_modified(&mut self) {
        self.modified = fingerprint(&self.editor.lines) != self.saved_fingerprint;
    }

    // ---- saving -------------------------------------------------------------------

    /// Whether the file changed on disk after it was loaded or last saved here.
    pub fn changed_on_disk(&self) -> bool {
        match (&self.path, self.disk_mtime) {
            (Some(p), Some(t)) => fileio::modified_time(p).is_some_and(|now| now != t),
            _ => false,
        }
    }

    fn encode(&self) -> Result<Vec<u8>, encoding::Unmappable> {
        let text = self.text();
        let trailing_newline = self.trailing_newline || (self.empty_origin && !text.is_empty());
        encoding::encode(
            &text,
            self.encoding,
            self.bom,
            self.line_ending,
            trailing_newline,
        )
    }

    fn write(&mut self, path: &Path, bytes: &[u8]) -> Result<()> {
        fileio::write_atomic(path, bytes).with_context(|| format!("saving {}", path.display()))?;
        self.set_path(path.to_path_buf());
        self.saved_fingerprint = fingerprint(&self.editor.lines);
        self.modified = false;
        self.disk_mtime = fileio::modified_time(path);
        Ok(())
    }

    /// Saves to the document's own path.
    pub fn save(&mut self) -> Result<()> {
        let path = self.path.clone().context("document has no file name")?;
        let bytes = self.encode()?;
        self.write(&path, &bytes)
    }

    /// Saves under a new path. Text the current encoding cannot represent is written as
    /// UTF-8 instead; returns `true` when that conversion happened.
    pub fn save_as(&mut self, path: &Path) -> Result<bool> {
        let mut converted = false;
        let bytes = match self.encode() {
            Ok(b) => b,
            Err(_) => {
                self.encoding = UTF_8;
                self.bom = false;
                converted = true;
                self.encode()?
            }
        };
        self.write(path, &bytes)?;
        Ok(converted)
    }

    // ---- selection ----------------------------------------------------------------

    /// Ordered, non-empty selection as a half-open range.
    pub fn selection_range(&self) -> Option<(Index2, Index2)> {
        let a = self.anchor?;
        let c = self.editor.cursor;
        if a < c {
            Some((a, c))
        } else if a > c {
            Some((c, a))
        } else {
            None
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let (s, e) = self.selection_range()?;
        Some(text_ops::slice(&self.editor.lines, s, e))
    }

    pub fn select_all(&mut self) {
        self.editor.clear_preferred_visual_col();
        self.anchor = Some(Index2::new(0, 0));
        self.editor.cursor = text_ops::end_of_text(&self.editor.lines);
    }

    /// Selects the word under `pos` (or the whitespace/symbol run if not on a word).
    pub fn select_word_at(&mut self, pos: Index2) {
        self.editor.clear_preferred_visual_col();
        let pos = text_ops::clamp(&self.editor.lines, pos);
        let line = text_ops::row(&self.editor.lines, pos.row);
        if line.is_empty() {
            self.editor.cursor = pos;
            self.anchor = None;
            return;
        }
        let at = pos.col.min(line.len() - 1);
        let class = |c: char| match c {
            c if c.is_alphanumeric() || c == '_' => 0,
            c if c.is_whitespace() => 1,
            _ => 2,
        };
        let k = class(line[at]);
        let mut s = at;
        while s > 0 && class(line[s - 1]) == k {
            s -= 1;
        }
        let mut e = at + 1;
        while e < line.len() && class(line[e]) == k {
            e += 1;
        }
        self.anchor = Some(Index2::new(pos.row, s));
        self.editor.cursor = Index2::new(pos.row, e);
    }

    pub fn select_line(&mut self, row: usize) {
        self.editor.clear_preferred_visual_col();
        let row = row.min(text_ops::last_row(&self.editor.lines));
        self.anchor = Some(Index2::new(row, 0));
        self.editor.cursor = if row < text_ops::last_row(&self.editor.lines) {
            Index2::new(row + 1, 0)
        } else {
            Index2::new(row, text_ops::row_len(&self.editor.lines, row))
        };
    }

    /// Mirrors the selection into the editor widget so it is drawn. edtui's selection is
    /// inclusive of its last cell, ours is half-open.
    pub fn sync_selection_for_render(&mut self) {
        self.editor.selection = self.selection_range().map(|(s, e)| {
            let last = if e.col > 0 {
                Index2::new(e.row, e.col - 1)
            } else {
                let r = e.row.saturating_sub(1);
                Index2::new(r, text_ops::row_len(&self.editor.lines, r))
            };
            Selection::new(s, last)
        });
    }

    // ---- text edits ---------------------------------------------------------------

    /// Removes the selection as one undo step. Returns whether anything was removed.
    pub fn delete_selection(&mut self) -> bool {
        self.typing_run = None;
        let Some((s, e)) = self.selection_range() else {
            self.anchor = None;
            return false;
        };
        self.editor.checkpoint();
        text_ops::delete(&mut self.editor.lines, s, e);
        self.editor.cursor = s;
        self.anchor = None;
        self.refresh_modified();
        true
    }

    /// Replaces the selection (if any) with `text`, as one undo step.
    pub fn insert_text(&mut self, text: &str) {
        self.typing_run = None;
        let text = text_ops::normalize_paste(text);
        if text.is_empty() {
            return;
        }
        self.editor.checkpoint();
        if let Some((s, e)) = self.selection_range() {
            text_ops::delete(&mut self.editor.lines, s, e);
            self.editor.cursor = s;
        }
        self.anchor = None;
        let at = self.editor.cursor;
        self.editor.cursor = text_ops::insert(&mut self.editor.lines, at, &text);
        self.refresh_modified();
    }

    pub fn undo(&mut self) {
        self.typing_run = None;
        self.editor.undo();
        self.anchor = None;
        self.editor.cursor = text_ops::clamp(&self.editor.lines, self.editor.cursor);
        self.refresh_modified();
    }

    pub fn redo(&mut self) {
        self.typing_run = None;
        self.editor.redo();
        self.anchor = None;
        self.editor.cursor = text_ops::clamp(&self.editor.lines, self.editor.cursor);
        self.refresh_modified();
    }

    /// Moves the cursor to a 1-based line number.
    pub fn goto_line(&mut self, line: usize) {
        self.editor.clear_preferred_visual_col();
        let row = line
            .saturating_sub(1)
            .min(text_ops::last_row(&self.editor.lines));
        self.anchor = None;
        self.editor.cursor = Index2::new(row, 0);
    }
}

fn default_line_ending() -> LineEnding {
    if cfg!(windows) {
        LineEnding::CrLf
    } else {
        LineEnding::Lf
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("forge-doc-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn open_edit_save_roundtrip_preserves_format() {
        let d = temp("rt");
        let f = d.join("a.weird-ext");
        fs::write(&f, "héllo\r\nwörld\r\n").unwrap();
        let mut doc = Document::open(&f).unwrap();
        assert!(!doc.modified);
        doc.editor.cursor = Index2::new(0, 5);
        doc.insert_text(" 🦀");
        assert!(doc.modified);
        doc.save().unwrap();
        assert!(!doc.modified);
        assert_eq!(fs::read(&f).unwrap(), "héllo 🦀\r\nwörld\r\n".as_bytes());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn undo_back_to_saved_state_clears_modified() {
        let mut doc = Document::untitled(1);
        doc.insert_text("abc");
        assert!(doc.modified);
        doc.undo();
        assert!(!doc.modified);
        doc.redo();
        assert!(doc.modified);
        assert_eq!(doc.text(), "abc");
    }

    #[test]
    fn selection_replace_and_delete() {
        let mut doc = Document::untitled(1);
        doc.insert_text("hello world");
        doc.anchor = Some(Index2::new(0, 0));
        doc.editor.cursor = Index2::new(0, 5);
        assert_eq!(doc.selected_text().as_deref(), Some("hello"));
        doc.insert_text("bye");
        assert_eq!(doc.text(), "bye world");
        doc.select_all();
        assert!(doc.delete_selection());
        assert_eq!(doc.text(), "");
        doc.undo();
        assert_eq!(doc.text(), "bye world");
    }

    #[test]
    fn empty_file_stays_empty_until_text_is_added() {
        let d = temp("empty");
        let f = d.join("e.txt");
        fs::write(&f, "").unwrap();
        let mut doc = Document::open(&f).unwrap();
        doc.save().unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"");
        doc.insert_text("a");
        doc.save().unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"a\n");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn binary_file_is_refused() {
        let d = temp("bin");
        let f = d.join("blob.dat");
        fs::write(&f, [0u8, 1, 2, 3, 0, 255, 0]).unwrap();
        assert!(Document::open(&f).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn missing_file_opens_as_new_document_bound_to_path() {
        let d = temp("new");
        let f = d.join("fresh.txt");
        let mut doc = Document::open(&f).unwrap();
        assert!(!f.exists());
        doc.insert_text("x");
        doc.save().unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "x\n");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn save_as_converts_unrepresentable_text_to_utf8() {
        let d = temp("conv");
        let f = d.join("latin.txt");
        fs::write(&f, b"caf\xe9 r\xe9sum\xe9\n").unwrap();
        let mut doc = Document::open(&f).unwrap();
        doc.insert_text("日本");
        assert!(doc.save().is_err());
        let g = d.join("out.txt");
        assert!(doc.save_as(&g).unwrap());
        assert!(fs::read_to_string(&g).unwrap().contains("日本"));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn word_and_line_selection() {
        let mut doc = Document::untitled(1);
        doc.insert_text("foo bar\nbaz");
        doc.select_word_at(Index2::new(0, 5));
        assert_eq!(doc.selected_text().as_deref(), Some("bar"));
        doc.select_line(0);
        assert_eq!(doc.selected_text().as_deref(), Some("foo bar\n"));
    }
}
