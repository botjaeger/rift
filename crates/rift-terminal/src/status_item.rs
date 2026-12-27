//! The menu bar icon (`remote_access`, macOS). The app shows it while it
//! runs; once no window is left, the phone gateway (`remote --managed`, a
//! background helper) shows it for as long as it runs, so Rift can still be
//! opened, or quit entirely, after its window quit. Its menu is a muda menu:
//! the app receives the picks through its menu event handler like the menu
//! bar's (ids [`PREFIX`]…); the gateway reads muda's channel in
//! [`run_helper`].

use std::sync::atomic::Ordering;

use muda::{ContextMenu, MenuItem, PredefinedMenuItem, Submenu};
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{NSImage, NSMenu, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_foundation::{NSData, NSSize, NSString};

/// The app icon as a line drawing, black on transparent, 36 px for an
/// 18 pt menu bar slot (`packaging/gen-icon.py`); a template image, so
/// macOS tints it.
const ICON: &[u8] = include_bytes!("../../../assets/icon/rift-menubar.png");

/// Every item's id starts with this; the rest is a menu bar id
/// (`action:new_window`) or one of the items below.
pub const PREFIX: &str = "status:";
/// Quit Rift and stop its background helpers.
pub const QUIT_COMPLETELY: &str = "status:quit_completely";
/// The gateway's item: open Rift.
const OPEN: &str = "status:open";
const QUIT_LABEL: &str = "Quit Rift Completely";

/// An icon in the menu bar; removed when dropped.
pub struct StatusItem {
    item: Retained<NSStatusItem>,
    _menu: Submenu,
}

impl StatusItem {
    pub fn new(mtm: MainThreadMarker, menu: Submenu) -> StatusItem {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = item.button(mtm) {
            match icon() {
                Some(image) => button.setImage(Some(&image)),
                None => button.setTitle(&NSString::from_str("Rift")),
            }
            button.setToolTip(Some(&NSString::from_str("Rift")));
        }
        // SAFETY: muda's submenu is an NSMenu that lives as long as `menu`,
        // which this item keeps
        let ns = unsafe { &*(menu.ns_menu() as *const NSMenu) };
        item.setMenu(Some(ns));
        StatusItem { item, _menu: menu }
    }
}

impl Drop for StatusItem {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

fn icon() -> Option<Retained<NSImage>> {
    let data = NSData::with_bytes(ICON);
    let image = NSImage::initWithData(NSImage::alloc(), &data)?;
    image.setSize(NSSize::new(18.0, 18.0));
    image.setTemplate(true);
    // VoiceOver names the button by its image
    image.setAccessibilityDescription(Some(&NSString::from_str("Rift")));
    Some(image)
}

fn item(id: &str, label: &str) -> MenuItem {
    MenuItem::with_id(id, label, true, None)
}

/// The app's menu: its windows and settings, and the full quit.
pub fn app_menu() -> Submenu {
    let menu = Submenu::new("Rift", true);
    let _ = menu.append_items(&[
        &item(&format!("{PREFIX}action:new_window"), "New Window"),
        &item(&format!("{PREFIX}action:open_settings"), "Settings…"),
        &PredefinedMenuItem::separator(),
        &item(QUIT_COMPLETELY, QUIT_LABEL),
    ]);
    menu
}

/// The Dock icon's own items, above the ones macOS adds.
fn dock_menu() -> Submenu {
    let menu = Submenu::new("Rift", true);
    let _ = menu.append_items(&[
        &item(&format!("{PREFIX}action:new_window"), "New Window"),
        &item(&format!("{PREFIX}action:new_tab"), "New Tab"),
    ]);
    menu
}

/// Give the Dock icon's menu New Window and New Tab.
pub fn install_dock_menu() {
    use muda::ContextMenu;
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};

    thread_local! {
        /// Kept for the whole run: AppKit asks for it at every right-click.
        static DOCK: Submenu = dock_menu();
    }

    extern "C-unwind" fn menu(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> *mut AnyObject {
        DOCK.with(|m| m.ns_menu().cast())
    }

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    // SAFETY: `delegate` is winit's application delegate, alive for the
    // whole run (as in `quit::route_app_quit`); the method has the selector's
    // exact signature (`- (NSMenu *)applicationDockMenu:(NSApplication *)`,
    // type "@@:@") and returns a menu that the thread local keeps
    unsafe {
        let delegate: *mut AnyObject = msg_send![&*app, delegate];
        if delegate.is_null() {
            return;
        }
        let cls = objc2::ffi::object_getClass(delegate) as *mut AnyClass;
        let imp: Imp = std::mem::transmute::<
            extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> *mut AnyObject,
            Imp,
        >(menu);
        objc2::ffi::class_replaceMethod(
            cls,
            objc2::sel!(applicationDockMenu:),
            imp,
            c"@@:@".as_ptr(),
        );
    }
}

/// The gateway's menu while no window is open.
fn helper_menu() -> Submenu {
    let menu = Submenu::new("Rift", true);
    let _ = menu.append_items(&[
        &item(OPEN, "Open Rift"),
        &PredefinedMenuItem::separator(),
        &item(QUIT_COMPLETELY, QUIT_LABEL),
    ]);
    menu
}

/// Bring Rift's windows to the front (a menu bar icon pick leaves the app
/// that was active in front).
pub fn activate() {
    if let Some(mtm) = MainThreadMarker::new() {
        #[allow(deprecated)]
        objc2_app_kit::NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    }
}

/// The gateway's main thread: an accessory app (no Dock icon, no menu bar)
/// that shows the icon while `shared.want` and answers its menu, until
/// `shared.done`.
pub fn run_helper(shared: &crate::remote::Tray) {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventMask};
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode};

    let Some(mtm) = MainThreadMarker::new() else {
        while !shared.done.load(Ordering::Acquire) {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    let events = muda::MenuEvent::receiver();
    let mut shown: Option<StatusItem> = None;
    while !shared.done.load(Ordering::Acquire) {
        let until = NSDate::dateWithTimeIntervalSinceNow(0.25);
        // SAFETY: the main thread's own event queue, default mode
        let event = unsafe {
            app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&until),
                NSDefaultRunLoopMode,
                true,
            )
        };
        if let Some(event) = event {
            app.sendEvent(&event);
        }
        let want = shared.want.load(Ordering::Acquire);
        if want != shown.is_some() {
            shown = want.then(|| StatusItem::new(mtm, helper_menu()));
        }
        while let Ok(e) = events.try_recv() {
            match e.id.0.as_str() {
                OPEN => open_rift(),
                QUIT_COMPLETELY => shared.quit.store(true, Ordering::Release),
                _ => {}
            }
        }
    }
}

/// The Rift.app a binary belongs to: the outermost app bundle it sits in (the
/// helper app lives inside Rift.app, so its own bundle is not it).
fn rift_bundle(exe: &std::path::Path) -> Option<&std::path::Path> {
    exe.ancestors()
        .filter(|a| a.extension().is_some_and(|e| e == "app"))
        .last()
}

/// Open Rift: the app this helper is part of (the binary itself outside a
/// bundle). The helper app has its own bundle identifier, so macOS hands the
/// launch to the window process, or starts one.
fn open_rift() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let spawned = match rift_bundle(&exe) {
        Some(b) => std::process::Command::new("/usr/bin/open").arg(b).spawn(),
        None => std::process::Command::new(&exe).spawn(),
    };
    match spawned {
        // reaped off this thread: the menu stays responsive
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => log::warn!("menu bar icon: could not open Rift: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::rift_bundle;
    use std::path::Path;

    #[test]
    fn open_rift_opens_the_main_app_not_the_helper_app_inside_it() {
        let helper = Path::new(
            "/Applications/Rift.app/Contents/Library/LoginItems/Rift Helper.app/Contents/MacOS/rift-terminal",
        );
        let main = Path::new("/Applications/Rift.app/Contents/MacOS/rift-terminal");
        assert_eq!(
            rift_bundle(helper),
            Some(Path::new("/Applications/Rift.app"))
        );
        assert_eq!(rift_bundle(main), Some(Path::new("/Applications/Rift.app")));
        // outside a bundle: the binary itself
        assert_eq!(
            rift_bundle(Path::new("/src/target/release/rift-terminal")),
            None
        );
    }
}
