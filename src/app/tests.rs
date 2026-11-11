use std::fs;
use std::path::PathBuf;

use edtui::Index2;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

use super::*;

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("forge-app-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    fs::canonicalize(&d).unwrap()
}

fn app_with(files: &[PathBuf]) -> App {
    let (app, errors) = App::new(Config::default(), files, Clipboard::memory_only());
    assert!(errors.is_empty(), "{errors:?}");
    app
}

fn press(app: &mut App, code: KeyCode, mods: KeyModifiers) {
    app.handle_event(Event::Key(KeyEvent::new(code, mods)));
}

fn ctrl(app: &mut App, c: char) {
    press(app, KeyCode::Char(c), KeyModifiers::CONTROL);
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        let code = if c == '\n' {
            KeyCode::Enter
        } else {
            KeyCode::Char(c)
        };
        press(app, code, KeyModifiers::NONE);
    }
}

fn key(app: &mut App, code: KeyCode) {
    press(app, code, KeyModifiers::NONE);
}

#[test]
fn new_document_edit_save_as_and_reopen() {
    let d = temp_dir("saveas");
    let mut app = app_with(&[]);
    type_text(&mut app, "héllo\nwörld");
    assert!(app.doc().modified);
    ctrl(&mut app, 's');
    let Overlay::Prompt(p) = &app.overlay else {
        panic!("save should ask for a name");
    };
    assert_eq!(p.kind, PromptKind::SaveAs);
    let target = d.join("note.custom-ext");
    app.overlay = Overlay::Prompt(Prompt {
        kind: PromptKind::SaveAs,
        input: LineInput::with_text(target.display().to_string()),
        fresh: false,
        after: After::Nothing,
    });
    key(&mut app, KeyCode::Enter);
    assert!(!app.doc().modified);
    assert_eq!(fs::read_to_string(&target).unwrap(), "héllo\nwörld\n");
    assert_eq!(app.doc().title(), "note.custom-ext");
}

#[test]
fn quit_with_unsaved_changes_asks_and_cancel_keeps_running() {
    let d = temp_dir("quit-cancel");
    let f = d.join("a.txt");
    fs::write(&f, "x\n").unwrap();
    let mut app = app_with(&[f]);
    type_text(&mut app, "y");
    ctrl(&mut app, 'q');
    assert!(!app.quit);
    assert!(matches!(
        app.overlay,
        Overlay::Confirm(Confirm::Unsaved { .. })
    ));
    key(&mut app, KeyCode::Esc);
    assert!(!app.quit);
    assert!(matches!(app.overlay, Overlay::None));
    assert!(app.doc().modified);
}

#[test]
fn quit_discard_does_not_write_the_file() {
    let d = temp_dir("quit-discard");
    let f = d.join("a.txt");
    fs::write(&f, "x\n").unwrap();
    let mut app = app_with(std::slice::from_ref(&f));
    type_text(&mut app, "y");
    ctrl(&mut app, 'q');
    key(&mut app, KeyCode::Char('d'));
    assert!(app.quit);
    assert_eq!(fs::read_to_string(&f).unwrap(), "x\n");
}

#[test]
fn quit_save_writes_then_quits() {
    let d = temp_dir("quit-save");
    let f = d.join("a.txt");
    fs::write(&f, "x\n").unwrap();
    let mut app = app_with(std::slice::from_ref(&f));
    type_text(&mut app, "y");
    ctrl(&mut app, 'q');
    key(&mut app, KeyCode::Char('s'));
    assert!(app.quit);
    assert_eq!(fs::read_to_string(&f).unwrap(), "yx\n");
}

#[test]
fn quit_walks_through_every_modified_document() {
    let d = temp_dir("quit-many");
    let (a, b) = (d.join("a.txt"), d.join("b.txt"));
    fs::write(&a, "a\n").unwrap();
    fs::write(&b, "b\n").unwrap();
    let mut app = app_with(&[a.clone(), b.clone()]);
    type_text(&mut app, "1");
    ctrl(&mut app, 'o');
    app.overlay = Overlay::None;
    app.switch_to(1);
    type_text(&mut app, "2");
    ctrl(&mut app, 'q');
    key(&mut app, KeyCode::Char('s'));
    assert!(!app.quit, "second document still needs an answer");
    assert!(matches!(
        app.overlay,
        Overlay::Confirm(Confirm::Unsaved { .. })
    ));
    key(&mut app, KeyCode::Char('d'));
    assert!(app.quit);
    assert_eq!(fs::read_to_string(&a).unwrap(), "1a\n");
    assert_eq!(fs::read_to_string(&b).unwrap(), "b\n");
}

#[test]
fn closing_modified_document_confirms_and_last_close_leaves_blank_document() {
    let mut app = app_with(&[]);
    type_text(&mut app, "draft");
    ctrl(&mut app, 'w');
    assert!(matches!(
        app.overlay,
        Overlay::Confirm(Confirm::Unsaved { .. })
    ));
    key(&mut app, KeyCode::Char('d'));
    assert_eq!(app.docs.len(), 1);
    assert!(app.doc().is_pristine_blank());
    assert!(!app.quit);
}

#[test]
fn ctrl_c_copies_and_never_quits() {
    let mut app = app_with(&[]);
    type_text(&mut app, "copy me");
    ctrl(&mut app, 'a');
    ctrl(&mut app, 'c');
    assert!(!app.quit);
    assert_eq!(app.clipboard.get(), "copy me");
}

#[test]
fn cut_and_paste_roundtrip_with_unicode() {
    let mut app = app_with(&[]);
    type_text(&mut app, "日本語 🦀 text");
    ctrl(&mut app, 'a');
    ctrl(&mut app, 'x');
    assert_eq!(app.doc().text(), "");
    ctrl(&mut app, 'v');
    ctrl(&mut app, 'v');
    assert_eq!(app.doc().text(), "日本語 🦀 text日本語 🦀 text");
    ctrl(&mut app, 'z');
    assert_eq!(app.doc().text(), "日本語 🦀 text");
}

#[test]
fn bracketed_paste_inserts_multiline_text() {
    let mut app = app_with(&[]);
    app.handle_event(Event::Paste("a\r\nb\nc".into()));
    assert_eq!(app.doc().text(), "a\nb\nc");
}

#[test]
fn external_paste_keeps_tabs_and_strips_controls() {
    let mut app = app_with(&[]);
    app.handle_event(Event::Paste("\u{FEFF}one\r\ntwo\r\n\tthree\u{0000}".into()));
    assert_eq!(app.doc().text(), "one\ntwo\n\tthree");
}

#[test]
fn find_selects_matches_and_cycles() {
    let mut app = app_with(&[]);
    type_text(&mut app, "foo bar foo\nbaz foo");
    ctrl(&mut app, 'f');
    type_text(&mut app, "foo");
    assert_eq!(app.doc().selection_range().unwrap().0, Index2::new(0, 0));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.doc().selection_range().unwrap().0, Index2::new(0, 8));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        app.doc().selection_range().unwrap().0,
        Index2::new(0, 0),
        "wraps"
    );
    press(&mut app, KeyCode::Enter, KeyModifiers::SHIFT);
    assert_eq!(app.doc().selection_range().unwrap().0, Index2::new(1, 4));
    key(&mut app, KeyCode::Esc);
    assert!(!app.find.open);
}

#[test]
fn typing_replaces_the_found_match() {
    let mut app = app_with(&[]);
    type_text(&mut app, "one two");
    ctrl(&mut app, 'f');
    type_text(&mut app, "two");
    key(&mut app, KeyCode::Esc);
    type_text(&mut app, "2");
    assert_eq!(app.doc().text(), "one 2");
}

#[test]
fn opening_the_same_file_twice_reuses_the_document() {
    let d = temp_dir("dedupe");
    let f = d.join("a.txt");
    fs::write(&f, "a\n").unwrap();
    let mut app = app_with(std::slice::from_ref(&f));
    app.handle_event(Event::Key(KeyEvent::new(
        KeyCode::Char('n'),
        KeyModifiers::CONTROL,
    )));
    assert_eq!(app.docs.len(), 2);
    app.open_path(&f).unwrap();
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.active, 0);
}

#[test]
fn open_replaces_pristine_blank_document() {
    let d = temp_dir("blank");
    let f = d.join("a.txt");
    fs::write(&f, "a\n").unwrap();
    let mut app = app_with(&[]);
    app.open_path(&f).unwrap();
    assert_eq!(app.docs.len(), 1);
    assert_eq!(app.doc().text(), "a");
}

#[test]
fn binary_and_directory_open_attempts_fail_without_creating_documents() {
    let d = temp_dir("binary");
    let bin = d.join("blob.bin");
    fs::write(&bin, [0u8, 159, 146, 150, 0, 1, 2]).unwrap();
    let mut app = app_with(&[]);
    assert!(app.open_path(&bin).is_err());
    assert!(app.open_path(&d).is_err());
    assert_eq!(app.docs.len(), 1);
    assert!(app.doc().is_pristine_blank());
}

#[test]
fn save_as_over_existing_file_asks_first() {
    let d = temp_dir("overwrite");
    let existing = d.join("old.txt");
    fs::write(&existing, "old\n").unwrap();
    let mut app = app_with(&[]);
    type_text(&mut app, "new");
    app.submit_save_as(&existing.display().to_string(), After::Nothing);
    assert!(matches!(
        app.overlay,
        Overlay::Confirm(Confirm::Overwrite { .. })
    ));
    assert_eq!(fs::read_to_string(&existing).unwrap(), "old\n");
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(fs::read_to_string(&existing).unwrap(), "old\n");
    app.submit_save_as(&existing.display().to_string(), After::Nothing);
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(fs::read_to_string(&existing).unwrap(), "new\n");
}

#[test]
fn saving_over_a_file_changed_elsewhere_asks_first() {
    let d = temp_dir("changed");
    let f = d.join("a.txt");
    fs::write(&f, "a\n").unwrap();
    let mut app = app_with(std::slice::from_ref(&f));
    type_text(&mut app, "mine ");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::write(&f, "theirs\n").unwrap();
    ctrl(&mut app, 's');
    assert!(matches!(
        app.overlay,
        Overlay::Confirm(Confirm::ChangedOnDisk { .. })
    ));
    assert_eq!(fs::read_to_string(&f).unwrap(), "theirs\n");
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(fs::read_to_string(&f).unwrap(), "mine a\n");
}

#[test]
fn goto_line_moves_cursor() {
    let mut app = app_with(&[]);
    type_text(&mut app, "a\nb\nc\nd");
    ctrl(&mut app, 'g');
    type_text(&mut app, "2");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.doc().cursor().row, 1);
}

#[test]
fn menu_commands_run() {
    let mut app = app_with(&[]);
    key(&mut app, KeyCode::F(10));
    assert!(matches!(app.overlay, Overlay::Menu(_)));
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.overlay, Overlay::Prompt(_)), "File > Open");
    key(&mut app, KeyCode::Esc);
    assert!(matches!(app.overlay, Overlay::None));
}

#[test]
fn document_switching_wraps_around() {
    let mut app = app_with(&[]);
    ctrl(&mut app, 'n');
    ctrl(&mut app, 'n');
    assert_eq!(app.active, 2);
    press(&mut app, KeyCode::PageDown, KeyModifiers::CONTROL);
    assert_eq!(app.active, 0);
    press(&mut app, KeyCode::PageUp, KeyModifiers::CONTROL);
    assert_eq!(app.active, 2);
}

#[test]
fn rendering_does_not_panic_at_any_size() {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let mut app = app_with(&[]);
    type_text(
        &mut app,
        "line one\nline two with 日本語 and a very long tail "
            .repeat(3)
            .as_str(),
    );
    ctrl(&mut app, 'f');
    type_text(&mut app, "line");
    for (w, h) in [(120, 40), (80, 24), (30, 8), (24, 6), (10, 3), (1, 1)] {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
    }
    for overlay in [
        Overlay::Help,
        Overlay::Message("boom".into()),
        Overlay::Menu(MenuState { top: 0, item: 0 }),
        Overlay::Confirm(Confirm::Unsaved { after: After::Quit }),
    ] {
        app.overlay = overlay;
        for (w, h) in [(100, 30), (24, 6), (5, 2)] {
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            t.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        }
    }
    app.open_prompt(PromptKind::Open, After::Nothing);
    let mut t = Terminal::new(TestBackend::new(40, 10)).unwrap();
    t.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
}

#[test]
fn typing_a_root_path_replaces_the_open_prefill() {
    let mut app = app_with(&[]);
    app.open_prompt(PromptKind::Open, After::Nothing);
    key(&mut app, KeyCode::Char('/'));
    key(&mut app, KeyCode::Char('x'));
    let Overlay::Prompt(p) = &app.overlay else {
        panic!("prompt closed");
    };
    assert_eq!(p.input.text, "/x");
}

#[test]
fn ctrl_l_toggles_rich_for_markdown_and_keeps_paste_open() {
    use crate::highlight::Language;
    use crate::theme::{background, muted};

    let d = temp_dir("rich-md");
    let f = d.join("note.md");
    fs::write(&f, "# Title\n- item\n").unwrap();
    let mut app = app_with(std::slice::from_ref(&f));
    assert_eq!(app.doc().language, Language::Markdown);
    assert!(app.doc().live);
    app.doc_mut().editor.cursor = Index2::new(1, 0);
    app.doc_mut().refresh_highlights();
    let hash = app
        .doc()
        .rich_highlights
        .iter()
        .find(|h| h.start == Index2::new(0, 0) && h.end == Index2::new(0, 1))
        .expect("concealed heading chrome");
    assert_eq!(hash.style.fg, Some(background()));

    ctrl(&mut app, 'l');
    assert!(!app.doc().live);
    assert!(app.status.as_ref().is_some_and(|s| s.text == "source"));
    let hash = app
        .doc()
        .rich_highlights
        .iter()
        .find(|h| h.start == Index2::new(0, 0) && h.end == Index2::new(0, 1))
        .expect("visible heading chrome");
    assert_eq!(hash.style.fg, Some(muted()));

    app.handle_event(Event::Paste(" pasted".into()));
    assert!(app.doc().text().contains("pasted"));
    ctrl(&mut app, 'l');
    assert!(app.doc().live);
    assert!(
        app.status
            .as_ref()
            .is_some_and(|s| s.text == "live preview")
    );
}

#[test]
fn open_rust_file_enables_syntect_without_panic() {
    use crate::highlight::Language;
    use edtui::SyntaxHighlighter;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    let d = temp_dir("rich-rs");
    let f = d.join("main.rs");
    fs::write(&f, "fn main() {}\n").unwrap();
    let mut app = app_with(std::slice::from_ref(&f));
    assert_eq!(app.doc().language, Language::Code("rs"));
    assert!(app.doc().live);
    assert!(SyntaxHighlighter::new("base16-ocean-dark", "rs").is_ok());
    let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
    t.draw(|frame| crate::ui::draw(frame, &mut app)).unwrap();
    ctrl(&mut app, 'l');
    assert!(!app.doc().live);
    assert!(app.status.as_ref().is_some_and(|s| s.text == "plain"));
    t.draw(|frame| crate::ui::draw(frame, &mut app)).unwrap();
}
