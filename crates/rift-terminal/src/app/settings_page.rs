//! The Settings page to open on: the one shown last, in any window and
//! across launches (`settings-page` in the data directory). A scripted run
//! keeps it only with a scratch data directory.

use super::*;
use crate::views::settings::Page;

const FILE: &str = "settings-page";

impl App {
    fn settings_page_file(&self) -> Option<std::path::PathBuf> {
        let scratch = std::env::var_os("XDG_DATA_HOME").is_some_and(|d| !d.is_empty());
        if self.script.is_some() && !scratch {
            return None;
        }
        rift_core::shell_integration::data_dir().map(|d| d.join(FILE))
    }

    /// At launch: the page the last run showed.
    pub(super) fn recall_settings_page(&mut self) {
        if let Some(text) = self
            .settings_page_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            && let Some(page) = Page::from_key(text.trim())
        {
            self.last_settings_page = page;
        }
    }

    /// Once per frame while Settings shows: a page this window just turned to
    /// is the last one (another window's Settings may show a different page).
    pub(super) fn remember_settings_page(&mut self) {
        let page = self.win.settings.page;
        if self.win.noted_page.replace(page) == Some(page) || page == self.last_settings_page {
            return;
        }
        self.last_settings_page = page;
        if let Some(file) = self.settings_page_file()
            && let Err(e) = rift_core::config::write_atomic(&file, &page.key())
        {
            log::warn!("settings page not remembered: {e}");
        }
    }

    /// Show Settings: its tab as it was, or a new one on the page shown last.
    pub(super) fn open_settings(&mut self) {
        let page = if self.win.settings.tab {
            self.win.settings.page
        } else {
            self.last_settings_page
        };
        self.win.settings.open_page(page);
    }
}
