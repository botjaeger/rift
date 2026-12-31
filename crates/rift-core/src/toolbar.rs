//! Toolbar buttons that a new version adds to a toolbar the user arranged.
//!
//! The defaults hold each button, so a config.toml without `toolbar_left`
//! and `toolbar_right` needs nothing. A file that lists its buttons gets a
//! new one once: each button offered is remembered in the seen list
//! (`<data dir>/toolbar-buttons`, one name per line), so a button that the
//! user removes afterwards stays away.

use crate::generated::{load_seen, save_seen};
use crate::{Config, ToolbarItem};
use std::path::Path;

/// The seen list's file name in the data directory.
pub const SEEN_FILE: &str = "toolbar-buttons";

/// The buttons added to the defaults after toolbars could be arranged, with
/// their config name and the button each one goes in front of (`None`: the
/// right end).
const ADDED: &[(&str, ToolbarItem, Option<ToolbarItem>)] = if crate::sys::SETTINGS_BUTTON {
    &[AI_LIMITS, ("settings", ToolbarItem::Settings, None)]
} else {
    &[AI_LIMITS]
};
const AI_LIMITS: (&str, ToolbarItem, Option<ToolbarItem>) = (
    "ai_limits",
    ToolbarItem::AiLimits,
    Some(ToolbarItem::Review),
);

/// Put `item` in front of `before`, on the side that shows it; without it,
/// at the right end. False: the toolbar has `item` already.
fn insert(config: &mut Config, item: ToolbarItem, before: Option<ToolbarItem>) -> bool {
    let (left, right) = config.toolbar();
    if left.contains(&item) || right.contains(&item) {
        return false;
    }
    for side in [&mut config.toolbar_left, &mut config.toolbar_right] {
        if let Some(i) = side.iter().position(|x| Some(*x) == before) {
            side.insert(i, item);
            return true;
        }
    }
    config.toolbar_right.push(item);
    true
}

/// Give the toolbar in `config_path` each button it was not offered before,
/// then remember them at `seen_path`. True: the file was written. A file
/// that does not load is never touched, and its buttons are not remembered.
pub fn sync(config_path: &Path, seen_path: &Path) -> std::io::Result<bool> {
    let mut seen = load_seen(seen_path)?;
    let new: Vec<_> = ADDED.iter().filter(|a| !seen.contains(a.0)).collect();
    if new.is_empty() {
        return Ok(false);
    }
    let mut config = match Config::try_load_from(config_path) {
        Ok(c) => c.unwrap_or_default(),
        Err(_) => return Ok(false),
    };
    let mut changed = false;
    for (name, item, before) in new {
        changed |= insert(&mut config, *item, *before);
        seen.insert((*name).to_string());
    }
    // the file first: should it fail, the button is offered again next time
    if changed {
        config.save_to(config_path)?;
    }
    save_seen(seen_path, &seen)?;
    Ok(changed)
}

/// [`sync`] for this user's config.toml and data directory.
pub fn sync_default() -> std::io::Result<bool> {
    let (Some(config), Some(data)) = (
        crate::config::config_path(),
        crate::shell_integration::data_dir(),
    ) else {
        return Ok(false);
    };
    sync(&config, &data.join(SEEN_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ToolbarItem::*;

    /// A scratch config.toml holding `text` and the path of its seen list.
    fn files(tag: &str, text: Option<&str>) -> (std::path::PathBuf, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("rift-toolbar-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let config = d.join("config.toml");
        if let Some(t) = text {
            std::fs::write(&config, t).unwrap();
        }
        (config, d.join(SEEN_FILE))
    }

    fn toolbar(config: &Path) -> (Vec<ToolbarItem>, Vec<ToolbarItem>) {
        Config::try_load_from(config).unwrap().unwrap().toolbar()
    }

    /// `right` as [`sync`] leaves it: with Settings at its end on Windows.
    fn offered(mut right: Vec<ToolbarItem>) -> Vec<ToolbarItem> {
        if cfg!(windows) {
            right.push(Settings);
        }
        right
    }

    #[cfg(windows)]
    #[test]
    fn windows_offers_settings_once_at_the_right_end() {
        let (config, seen) = files(
            "settings",
            Some("toolbar_left = []\ntoolbar_right = [\"review\", \"notifications\"]\n"),
        );
        // AI limits came with an earlier version, and the user removed it
        std::fs::write(&seen, "ai_limits\n").unwrap();
        assert!(sync(&config, &seen).unwrap());
        assert_eq!(
            toolbar(&config),
            (vec![], vec![Review, Notifications, Settings])
        );
        // removed by the user: it stays away
        let mut c = Config::try_load_from(&config).unwrap().unwrap();
        c.toolbar_right.retain(|i| *i != Settings);
        c.save_to(&config).unwrap();
        assert!(!sync(&config, &seen).unwrap());
        assert_eq!(toolbar(&config).1, vec![Review, Notifications]);
    }

    #[test]
    fn an_arranged_toolbar_gets_the_button_once_in_front_of_changes() {
        let (config, seen) = files(
            "front",
            Some(
                "# mine\ntoolbar_left = [\"settings\"]\ntoolbar_right = [\"explorer\", \"review\"]\n",
            ),
        );
        assert!(sync(&config, &seen).unwrap());
        assert_eq!(
            toolbar(&config),
            (vec![Settings], vec![Explorer, AiLimits, Review])
        );
        assert!(std::fs::read_to_string(&config).unwrap().contains("# mine"));
        // removed by the user: it stays away
        let mut c = Config::try_load_from(&config).unwrap().unwrap();
        c.toolbar_right.retain(|i| *i != AiLimits);
        c.save_to(&config).unwrap();
        assert!(!sync(&config, &seen).unwrap());
        assert_eq!(toolbar(&config), (vec![Settings], vec![Explorer, Review]));
    }

    #[test]
    fn the_button_follows_changes_to_the_left_or_goes_to_the_right_end() {
        let (config, seen) = files(
            "left",
            Some("toolbar_left = [\"review\"]\ntoolbar_right = []\n"),
        );
        assert!(sync(&config, &seen).unwrap());
        assert_eq!(toolbar(&config), (vec![AiLimits, Review], offered(vec![])));
        let (config, seen) = files(
            "end",
            Some("toolbar_left = []\ntoolbar_right = [\"notifications\"]\n"),
        );
        assert!(sync(&config, &seen).unwrap());
        assert_eq!(
            toolbar(&config),
            (vec![], offered(vec![Notifications, AiLimits]))
        );
    }

    #[test]
    fn a_default_toolbar_is_not_written() {
        let (config, seen) = files("default", Some("font_size = 14.0\n"));
        assert!(!sync(&config, &seen).unwrap());
        assert_eq!(
            std::fs::read_to_string(&config).unwrap(),
            "font_size = 14.0\n"
        );
        assert!(load_seen(&seen).unwrap().contains("ai_limits"));
        // no config at all: none is made
        let (config, seen) = files("none", None);
        assert!(!sync(&config, &seen).unwrap());
        assert!(!config.exists() && seen.exists());
    }

    #[test]
    fn a_rejected_config_is_left_alone_and_asked_again() {
        let bad = "toolbar_right = [\"review\"]\nfont_size = \"big\"\n";
        let (config, seen) = files("bad", Some(bad));
        assert!(!sync(&config, &seen).unwrap());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), bad);
        assert!(!seen.exists());
        std::fs::write(&config, "toolbar_right = [\"review\"]\n").unwrap();
        assert!(sync(&config, &seen).unwrap());
        assert_eq!(toolbar(&config).1, offered(vec![AiLimits, Review]));
    }
}
