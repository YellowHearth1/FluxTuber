//! Start-up options: saved settings, the command line and the variables used for checks.

use std::path::PathBuf;

use crate::pages::Page;
use crate::prefs::{Mode, Prefs, ThemeChoice};

/// Start-up options: saved settings, command line and the screenshot mode used for checks.
#[derive(Debug, Clone)]
pub struct Options {
    /// Saved settings, with overrides applied.
    pub prefs: Prefs,
    /// `APP_SCREENSHOT=out.png`: save a picture of the window and quit.
    pub screenshot: Option<PathBuf>,
    /// `APP_START=voice`: the page to open first.
    pub start: Option<Page>,
}

impl Options {
    /// Reads the saved settings, `--server URL`, and the `APP_*` variables.
    pub fn from_env_and_args() -> Self {
        let mut prefs = Prefs::load();
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            if arg == "--server"
                && let Some(url) = args.next()
            {
                prefs.server = url;
            }
        }
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        if let Some(lang) = var("APP_LANG") {
            prefs.language = Some(lang);
        }
        match var("APP_THEME").as_deref() {
            Some("light") => prefs.theme = ThemeChoice::Light,
            Some("dark") => prefs.theme = ThemeChoice::Dark,
            _ => {}
        }
        match var("APP_MODE").as_deref() {
            Some("manual") => prefs.mode = Mode::Manual,
            Some("simple") => prefs.mode = Mode::Simple,
            _ => {}
        }
        Self {
            prefs,
            screenshot: var("APP_SCREENSHOT").map(PathBuf::from),
            start: var("APP_START").and_then(|p| Page::from_name(&p)),
        }
    }
}
