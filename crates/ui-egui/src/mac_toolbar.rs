//! The tall macOS title bar of System Settings and Finder for an OS window TextureCraft opens.

/// Gives the AppKit windows titled `title` an empty unified toolbar, so AppKit draws the tall title bar with
/// the traffic lights centred in it. egui has no viewport command for it and a window's native handle needs
/// `unsafe` to become an `NSWindow`, so the window is found by title. Returns whether one was found.
pub(crate) fn unify(title: &str) -> bool {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSToolbar, NSWindowToolbarStyle};
    use objc2_foundation::NSString;

    // eframe runs the app on the main thread; anywhere else AppKit is out of reach.
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let title = NSString::from_str(title);
    let mut found = false;
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        if window.title().isEqualToString(&title) {
            found = true;
            if window.toolbar().is_none() {
                window.setToolbar(Some(&NSToolbar::new(mtm)));
                window.setToolbarStyle(NSWindowToolbarStyle::Unified);
            }
        }
    }
    found
}
