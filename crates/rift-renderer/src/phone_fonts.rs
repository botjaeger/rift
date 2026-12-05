//! Fonts on phones. cosmic-text treats iOS as a desktop Unix (Noto and
//! DejaVu fallbacks, fontconfig paths) and has no list for Android, so a
//! glyph the embedded fonts lack (emoji, CJK, ⏺ ✻ ⎿) found no face. Here
//! the OS's font folder is loaded and the fallback names its own families.

use glyphon::cosmic_text::Fallback;
use glyphon::{FontSystem, fontdb};
use unicode_script::Script;

#[cfg(target_os = "ios")]
const DIRS: &[&str] = &["/System/Library/Fonts"];
#[cfg(target_os = "android")]
const DIRS: &[&str] = &["/system/fonts", "/product/fonts"];

#[cfg(target_os = "ios")]
const COMMON: &[&str] = &[
    "Apple Color Emoji",
    "Apple Symbols",
    "Menlo",
    "PingFang SC",
    "Hiragino Sans",
    "Apple SD Gothic Neo",
    "Helvetica Neue",
];
#[cfg(target_os = "android")]
const COMMON: &[&str] = &[
    "Noto Color Emoji",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
    "Noto Sans Math",
    "Noto Sans CJK JP",
    "Roboto",
];

#[cfg(target_os = "ios")]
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
        &[]
    }

    fn script_fallback(&self, script: Script, locale: &str) -> &[&'static str] {
        by_script(script, locale)
    }
}

/// A font system over the OS's fonts with the phone's fallback order.
pub fn font_system() -> FontSystem {
    let mut db = fontdb::Database::new();
    for dir in DIRS {
        db.load_fonts_dir(dir);
    }
    FontSystem::new_with_locale_and_db_and_fallback("en-US".into(), db, PhoneFallback)
}
