mod app;
mod clipboard;
mod config;
mod document;
mod editing;
mod encoding;
mod fileio;
mod highlight;
mod keymap;
mod search;
mod terminal;
mod text_ops;
mod theme;
mod ui;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

use crate::app::App;
use crate::clipboard::Clipboard;

#[derive(Parser)]
#[command(version, about = env!("CARGO_PKG_DESCRIPTION"))]
struct Args {
    /// Files to open. Paths that do not exist yet are created on first save.
    files: Vec<PathBuf>,
    /// Do not capture the mouse, leaving selection and scrolling to the terminal.
    #[arg(long)]
    no_mouse: bool,
}

fn run(args: Args) -> anyhow::Result<()> {
    let mut startup_errors = Vec::new();
    let cfg = match config::load() {
        Ok(cfg) => cfg,
        Err(e) => {
            startup_errors.push(format!("config ignored: {e:#}"));
            config::Config::default()
        }
    };
    theme::init(cfg.theme);
    let mouse = cfg.editor.mouse && !args.no_mouse;
    let (mut app, open_errors) = App::new(cfg, &args.files, Clipboard::new());
    startup_errors.extend(open_errors);
    if !startup_errors.is_empty() {
        app.fail(startup_errors.join("\n\n"));
    }
    let (mut terminal, _guard) = terminal::start(mouse)?;
    app.run(&mut terminal)
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("forge-pad: {e:#}");
            ExitCode::FAILURE
        }
    }
}
