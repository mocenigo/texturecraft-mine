//! The macOS menu bar: the catalog's menus as AppKit menus (craft-menu), in place of the egui
//! menus in the title strip. Installed once, run in `logic` each frame and synced after the UI.
//! A key equivalent comes back as the key press it was, so the app's shortcuts run it; a click
//! runs the item's command as the egui menu would.

use craft_menu::{Chord, CommandRef, Gate, ItemKind, ItemRole, Layout, LayoutOptions, MenuBar, MenuRole, NativeMenu, Row, from_items, mac, mac_layout};

use crate::TextureCraftApp;
use crate::i18n::tr;
use crate::menus::{CATALOG, TOP, checked, enabled, item_label};

/// A Recent Projects entry; its `path` param is the project to open.
const RECENT: &str = "ui.recent.open";

/// Install the native menu bar; `None` when AppKit refuses it.
pub fn install(ctx: &egui::Context, app: &TextureCraftApp) -> Option<NativeMenu> {
    mac::install(ctx, &layout(app, &bar(app)).bar)
}

/// The Mac layout of `bar`, with the app's name, its translation of the labels the layout writes
/// itself, and the keymap's holder of a chord (a system item such as Minimize gives way to it).
fn layout(app: &TextureCraftApp, bar: &MenuBar) -> Layout {
    // From `ui.keymap`, the sync key, not `app.bindings`: Settings changes the keymap during `ui`, after `logic` synced them
    let map = crate::keymap::resolved(&app.ui.keymap, craft_keymap::Platform::current());
    let keys = |chord: &Chord| map.holder(chord);
    mac_layout(bar, &LayoutOptions::new(crate::os_window::name()).label(&|s| tr(s).to_string()).keys(&keys))
}

/// In `logic`, so a click runs while the window is hidden too (eframe skips `ui` then): grey the
/// menus while a modal window, a file dialog or shortcut recording holds the input, and run the items clicked since the last frame.
pub(crate) fn run(app: &mut TextureCraftApp, ctx: &egui::Context) {
    let modal = crate::docking::input_blocked(app, ctx) || app.file_dialogs.pending() > 0;
    let gate = Gate::default().modal(modal).recording_shortcut(crate::keymap::capturing(ctx)).text_editing(ctx.egui_wants_keyboard_input());
    let Some(menu) = app.native_menu.as_mut() else { return };
    menu.poll(ctx);
    menu.set_gate(gate);
    for command in menu.take_clicks(ctx) {
        match command.params.get("path").and_then(|p| p.as_str()) {
            Some(path) if command.id == RECENT => crate::windows::open_path(app, path),
            _ => crate::menus::invoke(app, ctx, &command.id),
        }
    }
    // A key equivalent reaches the app as a key press, which the UI runs. A minimized window runs
    // `logic` alone, so run Quit here from the press AppKit delivered instead of waiting for restore.
    let platform = craft_keymap::egui::platform(ctx);
    if ctx.input(|input| input.viewport().minimized == Some(true))
        && let Some(quit) = crate::keymap::shortcut_of(&app.ui.keymap, "ui.quit").and_then(crate::keymap::parse)
        && ctx.input_mut(|input| {
            let mut pressed = false;
            input.events.retain(|event| {
                let hit = matches!(event, egui::Event::Key { key, pressed: true, modifiers, .. }
                    if craft_keymap::egui::matches(&quit, *key, modifiers, platform));
                pressed |= hit;
                !hit
            });
            pressed
        })
    {
        crate::menus::invoke(app, ctx, "ui.quit");
    }
}

/// After the UI: bring the AppKit menus up to date. The key is the state each item shows and the
/// things its labels read, so the bar is built (and laid out) only when one of them moves.
pub(crate) fn sync(app: &mut TextureCraftApp) {
    let Some(mut menu) = app.native_menu.take() else { return };
    let states = states(app);
    let key = (&states, &app.ui.keymap, &app.ui.recent, &app.ui.prefs.language, app.session.project_open, app.session.tool.tool.label());
    for c in menu.sync_with(&key, || layout(app, &bar(app))) {
        log::info!("menu: {} is {} on macOS and {} in TextureCraft, which keeps it", c.shortcut.portable(), c.system, c.command.id);
    }
    app.native_menu = Some(menu);
}

/// What each catalog item shows: whether it is enabled and its check mark. Cheap to read, and equal
/// from one pass to the next while the menus would be the same.
fn states(app: &TextureCraftApp) -> Vec<(bool, Option<bool>)> {
    CATALOG.iter().filter(|item| item.label != "-").map(|item| (enabled(app, item.id), checked(app, item.id))).collect()
}

/// The catalog's menus as they are now: labels, shortcuts, enabled and checked, and the recent projects.
pub(crate) fn bar(app: &TextureCraftApp) -> MenuBar {
    let mut rows = Vec::new();
    let mut recent_done = false;
    for item in CATALOG {
        let path: Vec<&str> = [item.menu].into_iter().chain(item.sub).collect();
        if item.sub == Some("Recent Projects") && !recent_done {
            recent_done = true;
            for p in &app.ui.recent {
                rows.push(Row::new(&path, CommandRef::with_params(RECENT, serde_json::json!({ "path": p })), p.clone()));
            }
            if !app.ui.recent.is_empty() {
                rows.push(Row::separator(&path));
            }
        }
        if item.label == "-" {
            rows.push(Row::separator(&path));
            continue;
        }
        let in_reach = item.sub != Some("More Save Options") || app.session.project_open;
        let mut label = item_label(app, item).to_string();
        let mut shortcut = None;
        if let Some(chord) = crate::keymap::shortcut_of(&app.ui.keymap, item.id).and_then(crate::keymap::parse) {
            // AppKit shows only chords with Command or Control; a tool key (F8, B, Tab) keeps its
            // hint in the label, as the in-window menu showed it beside the item.
            if chord.has_command() {
                shortcut = Some(chord);
            } else {
                label = format!("{label}  {}", chord.display(craft_keymap::Platform::current()));
            }
        }
        let mut row = Row::new(&path, CommandRef::new(item.id), label)
            .enabled(in_reach && enabled(app, item.id))
            .kind(checked(app, item.id).map_or(ItemKind::Plain, ItemKind::Check));
        if let Some(chord) = shortcut {
            row = row.shortcut(chord);
        }
        rows.push(row);
    }
    let titles: Vec<String> = TOP.iter().map(|t| tr(t).to_string()).collect();
    for row in &mut rows {
        row.path = row.path.iter().map(|p| tr(p).to_string()).collect();
    }
    let mut bar = from_items(&titles.iter().map(String::as_str).collect::<Vec<_>>(), &rows);
    for (top, role) in [("File", MenuRole::File), ("Edit", MenuRole::Edit), ("Window", MenuRole::Window), ("Help", MenuRole::Help)] {
        bar.tag_menu(tr(top), role);
    }
    for (id, role) in [("ui.about", ItemRole::About), ("ui.settings", ItemRole::Settings), ("ui.quit", ItemRole::Quit)] {
        bar.tag_item(&CommandRef::new(id), role);
    }
    bar
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use crate::TextureCraftApp;

    #[test]
    fn a_pass_that_changes_nothing_keeps_the_menu_key() {
        let mut h = Harness::builder()
            .with_context_setup(crate::framework::install_headless)
            .build_eframe(|cc| TextureCraftApp::new(cc, texturecraft_engine::sample_session(128, 32).unwrap()));
        h.run();
        let before = super::states(h.state());
        h.run();
        assert_eq!(before, super::states(h.state()), "a pass that changed nothing leaves the menus as they are");
        let checkable = h.state().ui.hide_ui;
        h.state_mut().ui.hide_ui = !checkable;
        assert_ne!(before, super::states(h.state()), "a check mark that moved moves the key");
    }

    #[test]
    fn minimize_gives_cmd_m_to_a_user_binding_outside_the_menus() {
        let mut h = Harness::builder()
            .with_context_setup(crate::framework::install_headless)
            .build_eframe(|cc| TextureCraftApp::new(cc, texturecraft_engine::sample_session(128, 32).unwrap()));
        // As Settings' OK does in `ui`: no `logic` pass follows before the menu syncs
        h.state_mut().ui.keymap.insert("ui.wireframe".into(), "Ctrl+M".into());
        let app = h.state();
        let clashes = super::layout(app, &super::bar(app)).clashes;
        assert!(clashes.iter().any(|c| c.system == "Minimize" && c.command.id == "ui.wireframe"), "{clashes:?}");
    }
}
