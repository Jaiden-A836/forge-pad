# forge-pad

A simple, modeless terminal text editor for macOS, Linux and Windows. It opens any text file regardless of extension, keeps encoding and line endings intact, and uses familiar shortcuts.

## Build and run

```bash
cargo build --release
./target/release/forge-pad [FILE...]
```

Options: `--no-mouse` disables mouse capture (native terminal selection works again).

## Shortcuts

| Action | Keys |
|---|---|
| New / Open / Save | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` |
| Save as | `Ctrl+Shift+S` or `F12` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Shift+Z` or `Ctrl+Y` |
| Cut / Copy / Paste | `Ctrl+X` / `Ctrl+C` / `Ctrl+V` |
| Select all | `Ctrl+A` |
| Find | `Ctrl+F` (`Enter`/`F3` next, `Shift+Enter`/`Shift+F3` previous, `Alt+C` match case) |
| Go to line | `Ctrl+G` |
| Toggle rich highlighting | `Ctrl+L` |
| Close tab / Quit | `Ctrl+W` / `Ctrl+Q` |
| Next / previous tab | `Ctrl+PgDn` / `Ctrl+PgUp` |
| Menu / Help | `F10` / `F1` |

`Ctrl+C` always copies; it never quits. Terminals that cannot distinguish `Ctrl+Shift+<key>` from `Ctrl+<key>` use the `F12` and `Ctrl+Y` alternatives.

## Behavior

- Detects UTF-8, UTF-16 (with BOM) and common legacy encodings; saves in the original encoding.
- Preserves line endings, BOM and final newline. Files with mixed line endings are saved with the dominant style.
- Refuses binary files and files over 64 MiB.
- Saves atomically (temp file and rename), follows symlinks, keeps permissions, and warns if the file changed on disk.
- Respects `NO_COLOR`; falls back to 256 and 16 colors when truecolor is unavailable.
- Clipboard uses the system clipboard, with OSC 52 over SSH (tmux-aware) and an internal fallback.
- Bracketed paste and clipboard paste keep tabs/newlines, normalize CRLF and Unicode line breaks, and drop control characters.
- With soft wrap on, Up/Down move by visual wrap rows and keep a sticky screen column.
- Markdown files get Obsidian-style live preview in the same buffer (`Ctrl+L` toggles live conceal vs source). Other known languages use syntect syntax highlighting when rich mode is on.

## Configuration

Optional `~/.config/forge-pad/config.toml`:

```toml
[editor]
wrap = true
line_numbers = true
tab_width = 4
mouse = true
rich = true

[theme]
accent = "#D97839"
```

Theme keys: `background`, `surface`, `surface_raised`, `border`, `text_primary`, `muted`, `accent`, `rust`, `ok`, `warn`, `err`.

## Limitations

- Unsaved work is not recovered if the terminal is killed.
- Undo stores buffer snapshots (300 steps), which is memory-heavy for very large files.
- Only tested on macOS (tmux); Windows and Linux builds are type-checked only.

Built on a vendored, modified copy of [edtui](vendor/edtui). See `THIRD_PARTY_NOTICES.md`.
