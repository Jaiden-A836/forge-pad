//! Menu bar contents.

use crate::keymap::Command;

pub struct MenuItem {
    pub label: &'static str,
    pub shortcut: &'static str,
    pub command: Command,
}

pub struct Menu {
    pub title: &'static str,
    pub items: &'static [MenuItem],
}

const fn item(label: &'static str, shortcut: &'static str, command: Command) -> MenuItem {
    MenuItem {
        label,
        shortcut,
        command,
    }
}

pub const MENUS: &[Menu] = &[
    Menu {
        title: "File",
        items: &[
            item("New", "Ctrl+N", Command::New),
            item("Open…", "Ctrl+O", Command::Open),
            item("Save", "Ctrl+S", Command::Save),
            item("Save As…", "Ctrl+Shift+S / F12", Command::SaveAs),
            item("Close", "Ctrl+W", Command::Close),
            item("Next document", "Ctrl+PgDn", Command::NextDocument),
            item("Previous document", "Ctrl+PgUp", Command::PreviousDocument),
            item("Quit", "Ctrl+Q", Command::Quit),
        ],
    },
    Menu {
        title: "Edit",
        items: &[
            item("Undo", "Ctrl+Z", Command::Undo),
            item("Redo", "Ctrl+Shift+Z / Ctrl+Y", Command::Redo),
            item("Cut", "Ctrl+X", Command::Cut),
            item("Copy", "Ctrl+C", Command::Copy),
            item("Paste", "Ctrl+V", Command::Paste),
            item("Select All", "Ctrl+A", Command::SelectAll),
        ],
    },
    Menu {
        title: "Search",
        items: &[
            item("Find…", "Ctrl+F", Command::Find),
            item("Find Next", "F3", Command::FindNext),
            item("Find Previous", "Shift+F3", Command::FindPrevious),
            item("Go to Line…", "Ctrl+G", Command::GotoLine),
        ],
    },
    Menu {
        title: "View",
        items: &[item(
            "Toggle Rich Highlighting",
            "Ctrl+L",
            Command::ToggleRich,
        )],
    },
    Menu {
        title: "Help",
        items: &[item("Keyboard Shortcuts", "F1", Command::Help)],
    },
];
