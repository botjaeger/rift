//! Fonts on phones. cosmic-text treats iOS as a desktop Unix (Noto and
//! DejaVu fallbacks, fontconfig paths) and has no list for Android, so a
//! glyph the embedded fonts lack (emoji, CJK, ⏺ ✻ ⎿) found no face. Here
//! the OS's font folder is loaded and the fallback names its own families.

use glyphon::cosmic_text::Fallback;
use glyphon::{FontSystem, fontdb};
use unicode_script::Script;

#[cfg(any(target_os = "ios", all(test, target_os = "macos")))]
const DIRS: &[&str] = &["/System/Library/Fonts"];
#[cfg(target_os = "android")]
const DIRS: &[&str] = &["/system/fonts", "/product/fonts"];

#[cfg(any(target_os = "ios", all(test, target_os = "macos")))]
const COMMON: &[&str] = &[
    "Apple Color Emoji",
    "Apple Symbols",
    "Menlo",
    "PingFang SC",
    "Hiragino Sans",
    "Apple SD Gothic Neo",
    "Helvetica Neue",
    // the only face with ⏵ (Claude Code's "⏵⏵ auto mode on") and ⏻; without it
    // the search over every font met `.LastResort` first, which draws boxes
    "STIX Two Math",
];

/// Faces that claim characters they only draw as a box with a "?" in it.
#[cfg(any(target_os = "ios", all(test, target_os = "macos")))]
const FORBIDDEN: &[&str] = &[".LastResort"];
#[cfg(target_os = "android")]
const FORBIDDEN: &[&str] = &[];
#[cfg(target_os = "android")]
const COMMON: &[&str] = &[
    "Noto Color Emoji",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
    "Noto Sans Math",
    "Noto Sans CJK JP",
    "Roboto",
];

#[cfg(any(target_os = "ios", all(test, target_os = "macos")))]
fn by_script(script: Script, locale: &str) -> &'static [&'static str] {
    match script {
        Script::Han if locale.starts_with("ja") => &["Hiragino Sans", "PingFang SC"],
        Script::Han if locale.contains("TW") || locale.contains("HK") => &["PingFang TC"],
        Script::Han | Script::Bopomofo => &["PingFang SC", "Hiragino Sans"],
        Script::Hiragana | Script::Katakana => &["Hiragino Sans"],
        Script::Hangul => &["Apple SD Gothic Neo"],
        Script::Arabic => &["Geeza Pro"],
        Script::Hebrew => &["Arial Hebrew"],
        Script::Thai => &["Thonburi"],
        Script::Devanagari => &["Kohinoor Devanagari"],
        _ => &[],
    }
}

#[cfg(target_os = "android")]
fn by_script(script: Script, locale: &str) -> &'static [&'static str] {
    match script {
        Script::Han if locale.starts_with("ja") => &["Noto Sans CJK JP"],
        Script::Han if locale.contains("TW") || locale.contains("HK") => &["Noto Sans CJK TC"],
        Script::Han | Script::Bopomofo => &["Noto Sans CJK SC", "Noto Sans CJK JP"],
        Script::Hiragana | Script::Katakana => &["Noto Sans CJK JP"],
        Script::Hangul => &["Noto Sans CJK KR"],
        Script::Arabic => &["Noto Naskh Arabic"],
        Script::Hebrew => &["Noto Sans Hebrew"],
        Script::Thai => &["Noto Sans Thai"],
        Script::Devanagari => &["Noto Sans Devanagari"],
        _ => &[],
    }
}

struct PhoneFallback;

impl Fallback for PhoneFallback {
    fn common_fallback(&self) -> &[&'static str] {
        COMMON
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        FORBIDDEN
    }

    fn script_fallback(&self, script: Script, locale: &str) -> &[&'static str] {
        by_script(script, locale)
    }
}

/// A font system over the OS's fonts with the phone's fallback order.
#[cfg_attr(all(test, target_os = "macos"), allow(dead_code))]
pub fn font_system() -> FontSystem {
    let mut db = fontdb::Database::new();
    for dir in DIRS {
        db.load_fonts_dir(dir);
    }
    FontSystem::new_with_locale_and_db_and_fallback("en-US".into(), db, PhoneFallback)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use glyphon::{Attrs, Buffer, Family, Metrics, Shaping};

    /// The marks coding agents draw (Claude Code's ⏵⏵ auto mode, ⏺ ✻ ⎿,
    /// spinners, boxes, arrows, keys): each from a real face on iOS.
    const MARKS: &str =
        "⏵⏸⏺✻⎿✢✳✶✽⧉◐⌥↯❯▐▛▜▝▘⏻⇢⇄●○◯⎯─│╭╮╰╯✓✗✔✘⚠⚡↑↓←→•·…※▸▹►◆◇■□▪▫★☆⏱⏳⌘⇧⌃⎋⏎↵⇥⏴⏶⏷⏹⏯⧖⌛⟳↻⤷⤶⇡⇣";

    /// An installed iOS simulator runtime's fonts (the phone's own set).
    fn ios_fonts() -> Option<std::path::PathBuf> {
        let vols = std::fs::read_dir("/Library/Developer/CoreSimulator/Volumes").ok()?;
        vols.flatten().find_map(|v| {
            let rt = v
                .path()
                .join("Library/Developer/CoreSimulator/Profiles/Runtimes");
            std::fs::read_dir(rt).ok()?.flatten().find_map(|r| {
                let f = r
                    .path()
                    .join("Contents/Resources/RuntimeRoot/System/Library/Fonts");
                f.is_dir().then_some(f)
            })
        })
    }

    #[test]
    fn no_agent_mark_falls_to_a_box() {
        let Some(dir) = ios_fonts() else {
            eprintln!("no iOS simulator runtime: skipped");
            return;
        };
        let mut db = fontdb::Database::new();
        db.load_fonts_dir(&dir);
        let mut fs =
            FontSystem::new_with_locale_and_db_and_fallback("en-US".into(), db, PhoneFallback);
        let mut b = Buffer::new(&mut fs, Metrics::new(14.0, 17.0));
        b.set_text(
            &mut fs,
            MARKS,
            &Attrs::new().family(Family::Name("Menlo")),
            Shaping::Advanced,
            None,
        );
        b.shape_until_scroll(&mut fs, false);
        let mut bad = Vec::new();
        for run in b.layout_runs() {
            for g in run.glyphs {
                let face = fs
                    .db()
                    .face(g.font_id)
                    .map(|f| f.post_script_name.clone())
                    .unwrap_or_default();
                if g.glyph_id == 0 || face.contains("LastResort") {
                    bad.push(format!("{}={face}", &MARKS[g.start..g.end]));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}
