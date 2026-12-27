//! What the system asks of every app's drawing (macOS System Settings ›
//! Accessibility › Display): Reduce Transparency makes the window solid,
//! Increase Contrast darkens grey text and lines (`Theme::high_contrast`).
//! Read at launch and again whenever one changes (`watch`, macOS). A scripted run
//! ignores the system, so its pictures do not depend on the Mac they are
//! taken on; it reads `RIFT_A11Y_DISPLAY` ("transparency", "contrast", or
//! both, comma-separated). Elsewhere neither is known: both stay off.

/// Set for a scripted run in place of the system's settings.
pub const SCRIPT_ENV: &str = "RIFT_A11Y_DISPLAY";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DisplayOptions {
    pub reduce_transparency: bool,
    pub increase_contrast: bool,
}

impl DisplayOptions {
    /// The options in force now.
    pub fn read(scripted: bool) -> DisplayOptions {
        if scripted {
            return Self::parse(&std::env::var(SCRIPT_ENV).unwrap_or_default());
        }
        Self::system()
    }

    fn parse(list: &str) -> DisplayOptions {
        let has = |name: &str| list.split(',').any(|w| w.trim() == name);
        DisplayOptions {
            reduce_transparency: has("transparency"),
            increase_contrast: has("contrast"),
        }
    }

    #[cfg(target_os = "macos")]
    fn system() -> DisplayOptions {
        let ws = objc2_app_kit::NSWorkspace::sharedWorkspace();
        DisplayOptions {
            reduce_transparency: ws.accessibilityDisplayShouldReduceTransparency(),
            increase_contrast: ws.accessibilityDisplayShouldIncreaseContrast(),
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn system() -> DisplayOptions {
        DisplayOptions::default()
    }

    /// The window opacity to draw with, of the one configured.
    pub fn opacity(self, configured: f32) -> f32 {
        if self.reduce_transparency {
            1.0
        } else {
            configured
        }
    }

    /// `theme` as these options ask for it, at the opacity configured.
    pub fn apply(self, mut theme: rift_core::Theme, opacity: f32) -> rift_core::Theme {
        if self.increase_contrast {
            theme = theme.high_contrast();
        }
        theme.ground_alpha = self.opacity(opacity);
        theme
    }
}

/// Call `changed` on the main thread whenever the user changes one of the
/// display options, for as long as the app runs.
#[cfg(target_os = "macos")]
pub fn watch(changed: impl Fn() + 'static) {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSString;

    let block = block2::RcBlock::new(move |_: *mut AnyObject| changed());
    let name = NSString::from_str("NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification");
    let none: Option<&AnyObject> = None;
    // SAFETY: the workspace's own center (this notification is posted there
    // only) lives as long as the process; it copies the block, and the
    // observer it returns is never removed, so it is leaked on purpose. A
    // nil queue calls the block on the posting thread, the main one
    unsafe {
        let ws = objc2_app_kit::NSWorkspace::sharedWorkspace();
        let center: Retained<AnyObject> = msg_send![&*ws, notificationCenter];
        let observer: Retained<AnyObject> = msg_send![
            &*center,
            addObserverForName: &*name,
            object: none,
            queue: none,
            usingBlock: &*block
        ];
        std::mem::forget(observer);
    }
}

#[cfg(test)]
mod tests {
    use super::DisplayOptions;

    #[test]
    fn options_change_only_what_they_name() {
        let plain = rift_core::theme::load_by_name("paper");
        let none = DisplayOptions::parse("");
        assert_eq!(none, DisplayOptions::default());
        let t = none.apply(plain.clone(), 0.5);
        assert_eq!((t.ground_alpha, t.text_muted), (0.5, plain.text_muted));

        let solid = DisplayOptions::parse("transparency");
        let t = solid.apply(plain.clone(), 0.5);
        assert_eq!((t.ground_alpha, t.text_muted), (1.0, plain.text_muted));

        let both = DisplayOptions::parse("contrast, transparency");
        assert!(both.increase_contrast && both.reduce_transparency);
        let t = both.apply(plain.clone(), 0.5);
        assert_eq!(t.ground_alpha, 1.0);
        assert!(t.text_muted.contrast(t.selected()) >= 6.99);
        assert_eq!((t.bg, t.fg), (plain.bg, plain.fg));
    }
}
