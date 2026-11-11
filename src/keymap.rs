//! Global shortcuts. Everything not listed here is an editing key handled by `editing`.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    New,
    Open,
    Save,
    SaveAs,
    Close,
    Quit,
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
    SelectAll,
    Find,
    FindNext,
    FindPrevious,
    GotoLine,
    NextDocument,
    PreviousDocument,
    Menu,
    Help,
    ToggleRich,
}

/// Maps a key to a command. Terminals without the kitty keyboard protocol cannot tell
/// `Ctrl+Shift+S` from `Ctrl+S`, so Save As and Redo also have `F12` / `Ctrl+Y`.
pub fn command_for(key: &KeyEvent) -> Option<Command> {
    use Command::*;
    let m = key.modifiers;
    let ctrl = m.contains(KeyModifiers::CONTROL);
    let alt = m.contains(KeyModifiers::ALT);
    let shift = m.contains(KeyModifiers::SHIFT);
    if ctrl && alt {
        return None;
    }
    match key.code {
        KeyCode::Char(c) if ctrl => Some(match c.to_ascii_lowercase() {
            'n' => New,
            'o' => Open,
            's' if shift => SaveAs,
            's' => Save,
            'w' => Close,
            'q' => Quit,
            'z' if shift => Redo,
            'z' => Undo,
            'y' => Redo,
            'c' if shift => return None,
            'c' => Copy,
            'x' => Cut,
            'v' if shift => return None,
            'v' => Paste,
            'a' => SelectAll,
            'f' => Find,
            'g' => GotoLine,
            'l' => ToggleRich,
            _ => return None,
        }),
        KeyCode::Char('.') if alt => Some(NextDocument),
        KeyCode::Char(',') if alt => Some(PreviousDocument),
        KeyCode::PageDown if ctrl => Some(NextDocument),
        KeyCode::PageUp if ctrl => Some(PreviousDocument),
        KeyCode::Insert if ctrl => Some(Copy),
        KeyCode::Insert if shift => Some(Paste),
        KeyCode::Delete if shift => Some(Cut),
        KeyCode::F(1) => Some(Help),
        KeyCode::F(3) if shift => Some(FindPrevious),
        KeyCode::F(3) => Some(FindNext),
        KeyCode::F(10) => Some(Menu),
        KeyCode::F(12) => Some(SaveAs),
        KeyCode::F(4) if ctrl => Some(Close),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(code: KeyCode, m: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, m)
    }

    #[test]
    fn required_shortcuts_are_mapped() {
        let c = KeyModifiers::CONTROL;
        let cs = KeyModifiers::CONTROL | KeyModifiers::SHIFT;
        let table = [
            ('n', c, Command::New),
            ('o', c, Command::Open),
            ('s', c, Command::Save),
            ('S', cs, Command::SaveAs),
            ('s', cs, Command::SaveAs),
            ('z', c, Command::Undo),
            ('Z', cs, Command::Redo),
            ('c', c, Command::Copy),
            ('x', c, Command::Cut),
            ('v', c, Command::Paste),
            ('a', c, Command::SelectAll),
            ('f', c, Command::Find),
            ('q', c, Command::Quit),
            ('l', c, Command::ToggleRich),
        ];
        for (ch, m, want) in table {
            assert_eq!(command_for(&k(KeyCode::Char(ch), m)), Some(want), "{ch}");
        }
    }

    #[test]
    fn plain_text_and_altgr_are_not_commands() {
        assert_eq!(
            command_for(&k(KeyCode::Char('s'), KeyModifiers::NONE)),
            None
        );
        assert_eq!(
            command_for(&k(
                KeyCode::Char('q'),
                KeyModifiers::CONTROL | KeyModifiers::ALT
            )),
            None
        );
    }
}
