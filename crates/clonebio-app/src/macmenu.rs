//! The real macOS menu bar (over `muda`), built from the same table as the in-window menu ([`crate::glue::menu::menus`]), so labels,
//! shortcuts and commands cannot differ. Items are enabled and disabled from the app's state each frame. A click arrives as an id
//! string that [`take`] turns back into a [`Cmd`]. Mac only: Windows and Linux keep the in-window menu.
// Some objc2 calls are safe in the pinned version but unsafe in others; the blocks stay so a version bump still compiles.
#![allow(unused_unsafe)]
use crate::glue::{menu::{self, Accel, Entry, Facts}, Cmd};
use eframe::egui::{Context, Key};
use muda::{accelerator::Accelerator, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use std::{cell::RefCell, sync::{atomic::{AtomicBool, Ordering}, Mutex}};

static CLICKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// True once the system menu bar is installed (the in-window menu is then not offered, and the menu's own shortcuts are not read twice).
pub fn active() -> bool { ACTIVE.load(Ordering::Relaxed) }

struct Bar { menu: Menu, items: Vec<(MenuItem, Cmd)>, recent_sub: Option<Submenu>, recent: Vec<String>, shown: Option<(Facts, bool)> }
thread_local! { static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) }; }

fn code(k: Key) -> Option<&'static str> {
    Some(match k {
        Key::A => "KeyA", Key::B => "KeyB", Key::C => "KeyC", Key::D => "KeyD", Key::E => "KeyE", Key::F => "KeyF", Key::G => "KeyG", Key::I => "KeyI", Key::K => "KeyK",
        Key::M => "KeyM", Key::N => "KeyN", Key::O => "KeyO", Key::Q => "KeyQ", Key::R => "KeyR", Key::S => "KeyS", Key::T => "KeyT", Key::V => "KeyV", Key::W => "KeyW",
        Key::X => "KeyX", Key::Y => "KeyY", Key::Z => "KeyZ", Key::Comma => "Comma", Key::Slash => "Slash", Key::Tab => "Tab", Key::F1 => "F1", Key::F11 => "F11",
        Key::Num1 => "Digit1", Key::Num2 => "Digit2", Key::Num3 => "Digit3", Key::Num4 => "Digit4", Key::Num5 => "Digit5", Key::Num6 => "Digit6", Key::Num7 => "Digit7", Key::Num8 => "Digit8", Key::Num9 => "Digit9",
        _ => return None,
    })
}
/// The accelerator text muda parses (`super+shift+KeyN`); `None` when the key has no name there.
pub fn accel_text(a: &Accel) -> Option<String> {
    let mut s = String::new();
    if a.ctrl_only { s += "control+"; } else if !a.bare { s += "super+"; }
    if a.alt { s += "alt+"; }
    if a.shift { s += "shift+"; }
    Some(s + code(a.key)?)
}
fn accel(a: &Option<Accel>) -> Option<Accelerator> { a.as_ref().and_then(accel_text).and_then(|t| t.parse().ok()) }

fn build(entries: &[Entry], sub: &Submenu, items: &mut Vec<(MenuItem, Cmd)>, recent_sub: &mut Option<Submenu>) {
    for e in entries {
        match e {
            Entry::Sep => { let _ = sub.append(&PredefinedMenuItem::separator()); }
            Entry::Item(label, cmd, ac, _) => {
                let it = MenuItem::with_id(format!("c{}", items.len()), *label, true, accel(ac));
                let _ = sub.append(&it);
                items.push((it, cmd.clone()));
            }
            Entry::Sub(label, es) => { let s = Submenu::new(*label, true); build(es, &s, items, recent_sub); let _ = sub.append(&s); }
            Entry::Role(r) => { let _ = match *r { "hide" => sub.append(&PredefinedMenuItem::hide(None)), "hide-others" => sub.append(&PredefinedMenuItem::hide_others(None)), _ => sub.append(&PredefinedMenuItem::show_all(None)) }; }
            Entry::Recent => { let s = Submenu::new("Open Recent", true); let _ = sub.append(&s); *recent_sub = Some(s); }
        }
    }
}

/// Make the process a normal foreground application and bring it to the front. A bare `target/release/clonebio-app` has no bundle, and
/// a process without one is only given a menu bar (and only allowed to put a modal open panel on screen) once it is `Regular` and active.
/// winit does this too, for an unbundled process, but not for a bundled one whose Info.plist it defers to, and not again after launch;
/// doing it here as well costs nothing and makes the two ways of starting the app behave the same.
fn become_foreground() {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    #[allow(deprecated)]
    unsafe {
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular { app.setActivationPolicy(NSApplicationActivationPolicy::Regular); }
        app.activateIgnoringOtherApps(true);
    }
}

/// Whether `NSApp.mainMenu` really is a menu with items now. muda's `init_for_nsapp` cannot fail loudly, and winit installs a default
/// menu of its own just before the window is made, so this is the only honest answer to "is there a menu bar?".
fn menu_installed() -> bool {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else { return false };
    unsafe { NSApplication::sharedApplication(mtm).mainMenu() }.is_some_and(|m| unsafe { m.numberOfItems() } > 1)
}

/// Write every shifted shortcut the way AppKit reads it: with the shifted character.
///
/// muda gives an `NSMenuItem` a lower-case key equivalent and puts Shift in the modifier mask (`"o"` + ⇧⌘ for `Open Folder…`). AppKit does
/// not match a key press that way. It compares the press's `charactersIgnoringModifiers` against the key equivalent, and a real ⇧⌘O arrives
/// as `"O"`, so it matches no item at all; meanwhile a plain ⌘O matches the *first* item in menu order whose key equivalent is `"o"` —
/// `Open Folder…`, which sits above `Open…` in the File menu. That is the whole of "⌘O and ⇧⌘O do not open a file and a folder": one did the
/// wrong thing and the other did nothing, and the same went for every other shifted shortcut (⇧⌘N, ⇧⌘S, ⇧⌘G, ⇧⌘K, ⇧⌘A, ⇧⌘D, ⇧⌘E, ⇧⌘C, ⇧⌘Z).
///
/// Mac menus written by hand or by Interface Builder store the shifted character and keep Shift in the mask, so that is what this puts back.
/// The menu still draws "⇧⌘O": AppKit renders the mask, not the letter's case.
fn fix_shifted_keys() {
    use objc2_app_kit::{NSApplication, NSEventModifierFlags as F, NSMenu};
    use objc2_foundation::{MainThreadMarker, NSString};
    fn walk(m: &NSMenu) {
        for i in 0..unsafe { m.numberOfItems() } {
            let Some(it) = (unsafe { m.itemAtIndex(i) }) else { continue };
            if let Some(sub) = unsafe { it.submenu() } { walk(&sub); }
            let key = unsafe { it.keyEquivalent() }.to_string();
            if !unsafe { it.keyEquivalentModifierMask() }.contains(F::NSEventModifierFlagShift) { continue }
            // only letters: for a digit or a punctuation key the shifted character depends on the keyboard layout, and the table uses none
            if key.len() != 1 || !key.chars().all(|c| c.is_ascii_lowercase()) { continue }
            unsafe { it.setKeyEquivalent(&NSString::from_str(&key.to_ascii_uppercase())) };
        }
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    if let Some(m) = unsafe { NSApplication::sharedApplication(mtm).mainMenu() } { walk(&m); }
}

/// Install the menu bar. Call once, from the creation callback (the main thread, with the application running).
pub fn install(ctx: &Context) {
    become_foreground();
    let menu = Menu::new();
    let (mut items, mut recent_sub) = (vec![], None);
    let mut windows = None; let mut help = None;
    for (name, es) in menu::menus() {
        let s = Submenu::new(name, true);
        build(&es, &s, &mut items, &mut recent_sub);
        let _ = menu.append(&s);
        if name == "Window" { windows = Some(s.clone()); }
        if name == "Help" { help = Some(s.clone()); }
    }
    menu.init_for_nsapp();
    if let Some(w) = windows { w.set_as_windows_menu_for_nsapp(); }
    if let Some(h) = help { h.set_as_help_menu_for_nsapp(); }
    fix_shifted_keys();
    let c = ctx.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| { CLICKED.lock().unwrap().push(e.id.0.clone()); c.request_repaint(); }));
    BAR.with(|b| *b.borrow_mut() = Some(Bar { menu, items, recent_sub, recent: vec![], shown: None }));
    // Only claim the system menu bar once it is really there: the in-window menu and the window's own shortcut handling stand in for it
    // when it is not, instead of the app being left with no menus and no shortcuts at all.
    ACTIVE.store(menu_installed(), Ordering::Relaxed);
    if std::env::var_os("CLONEBIO_DUMP_MENU").is_some() { dump(); }
}

/// `CLONEBIO_DUMP_MENU=1`: print `NSApp.mainMenu` with the key equivalent AppKit matches each item against. What the menu bar really holds,
/// not what we meant to put there.
pub fn dump() {
    use objc2_app_kit::{NSApplication, NSMenu};
    use objc2_foundation::MainThreadMarker;
    fn walk(m: &NSMenu, depth: usize) {
        for i in 0..unsafe { m.numberOfItems() } {
            let Some(it) = (unsafe { m.itemAtIndex(i) }) else { continue };
            let (title, key) = unsafe { (it.title().to_string(), it.keyEquivalent().to_string()) };
            let mods = unsafe { it.keyEquivalentModifierMask() };
            let mut acc = String::new();
            if !key.is_empty() {
                use objc2_app_kit::NSEventModifierFlags as F;
                if mods.contains(F::NSEventModifierFlagControl) { acc += "ctrl+"; }
                if mods.contains(F::NSEventModifierFlagOption) { acc += "alt+"; }
                if mods.contains(F::NSEventModifierFlagShift) { acc += "shift+"; }
                if mods.contains(F::NSEventModifierFlagCommand) { acc += "cmd+"; }
                acc += &key;
            }
            println!("{:indent$}{title}{}{}", "", if acc.is_empty() { "" } else { "  [" }, if acc.is_empty() { String::new() } else { acc + "]" }, indent = depth * 2);
            if let Some(sub) = unsafe { it.submenu() } { walk(&sub, depth + 1); }
        }
    }
    let Some(mtm) = MainThreadMarker::new() else { return println!("menu dump: not the main thread") };
    match unsafe { NSApplication::sharedApplication(mtm).mainMenu() } {
        None => println!("menu dump: NSApp.mainMenu is nil (no menu bar)"),
        Some(m) => { println!("menu dump: NSApp.mainMenu, {} titles", unsafe { m.numberOfItems() }); walk(&m, 0); }
    }
}

/// Run `CLONEBIO_TEST_KEYS` once, as soon as the window is the key window and the items have been enabled from the app's state, so the
/// test sees the menu a person would be pressing against rather than the half-built one of the creation callback.
fn key_test_tick() {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Ordering::Relaxed) { return }
    let Ok(spec) = std::env::var("CLONEBIO_TEST_KEYS") else { return DONE.store(true, Ordering::Relaxed) };
    let Some(mtm) = MainThreadMarker::new() else { return };
    // once the window exists and a frame has run, so the items carry the enabled state the app gave them
    let app = NSApplication::sharedApplication(mtm);
    if unsafe { app.windows() }.is_empty() { return }
    DONE.store(true, Ordering::Relaxed);
    test_keys(&spec);
}

/// `CLONEBIO_TEST_KEYS=cmd+o,cmd+shift+o,…`: for each combo, print the menu item a real press of it would reach.
pub fn test_keys(spec: &str) {
    for combo in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        match probe_key(combo) {
            None => println!("key test {combo}: no menu bar, or the event could not be made"),
            Some((hit, cmds)) => println!("key test {combo}: matched={hit} fired={cmds:?}"),
        }
    }
}

/// Hand AppKit a key-down event for `combo` ("cmd+shift+o", "cmd+comma") and let the menu bar match it, exactly as it does when the key is
/// pressed: `performKeyEquivalent` is AppKit's own matching, not a copy of it. Returns whether an item claimed the key and the commands it
/// ran — which are swallowed here, so this only looks. `None` if there is no menu bar.
///
/// This is how the shifted-shortcut fault was found and is how [`fix_shifted_keys`] is kept honest; `tests/macmenu_keys.rs` walks the whole
/// menu table through it.
pub fn probe_key(combo: &str) -> Option<(bool, Vec<Cmd>)> {
    use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags as F, NSEventType};
    use objc2_foundation::{MainThreadMarker, NSPoint, NSString};
    let mtm = MainThreadMarker::new()?;
    let app = NSApplication::sharedApplication(mtm);
    let main = unsafe { app.mainMenu() }?;
    let mut flags = F::empty();
    let mut chars = String::new();
    for part in combo.split('+') {
        match part {
            "cmd" | "super" => flags |= F::NSEventModifierFlagCommand,
            "shift" => flags |= F::NSEventModifierFlagShift,
            "alt" | "option" => flags |= F::NSEventModifierFlagOption,
            "ctrl" | "control" => flags |= F::NSEventModifierFlagControl,
            "comma" => chars = ",".into(),
            "slash" => chars = "/".into(),
            k => chars = k.to_lowercase(),
        }
    }
    // As the keyboard really delivers it: the key's own code, and characters that carry the shift (⇧⌘O arrives as "O", not "o"), aimed at
    // the app's window. Anything less and AppKit's matching is not the matching a real press gets.
    let code: u16 = match chars.as_str() {
        "a" => 0, "s" => 1, "d" => 2, "f" => 3, "h" => 4, "g" => 5, "z" => 6, "x" => 7, "c" => 8, "v" => 9,
        "b" => 11, "q" => 12, "w" => 13, "e" => 14, "r" => 15, "y" => 16, "t" => 17, "o" => 31, "u" => 32,
        "i" => 34, "p" => 35, "l" => 37, "j" => 38, "k" => 40, "n" => 45, "m" => 46,
        "," => 43, "/" => 44, "[" => 33, "]" => 30,
        "1" => 18, "2" => 19, "3" => 20, "4" => 21, "5" => 23, "6" => 22, "7" => 26, "8" => 28, "9" => 25,
        _ => 0,
    };
    let sent = if flags.contains(F::NSEventModifierFlagShift) { chars.to_uppercase() } else { chars.clone() };
    let win = unsafe { app.keyWindow().or_else(|| app.mainWindow()).map_or_else(|| app.windows().iter().next().map_or(0, |w| w.windowNumber()), |w| w.windowNumber()) };
    let ev = unsafe {
        NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown, NSPoint::new(0.0, 0.0), flags, 0.0, win, None,
            &NSString::from_str(&sent), &NSString::from_str(&sent), false, code)
    }?;
    let held = std::mem::take(&mut *CLICKED.lock().unwrap());
    let hit = unsafe { main.performKeyEquivalent(&ev) };
    let ids = std::mem::take(&mut *CLICKED.lock().unwrap());
    CLICKED.lock().unwrap().extend(held);
    let cmds = BAR.with(|b| {
        let b = b.borrow();
        let Some(bar) = b.as_ref() else { return vec![] };
        ids.iter().filter_map(|id| id.strip_prefix('c')).filter_map(|n| n.parse::<usize>().ok()).filter_map(|i| bar.items.get(i)).map(|(_, c)| c.clone()).collect()
    });
    Some((hit, cmds))
}

/// What was clicked since the last frame.
pub fn take() -> Vec<Cmd> {
    let ids: Vec<String> = std::mem::take(&mut *CLICKED.lock().unwrap());
    BAR.with(|b| {
        let b = b.borrow();
        let Some(bar) = b.as_ref() else { return vec![] };
        ids.iter().filter_map(|id| {
            if id == "r-clear" { return Some(Cmd::ClearRecent) }
            if let Some(i) = id.strip_prefix('r').and_then(|n| n.parse::<usize>().ok()) { return Some(Cmd::OpenRecent(i)) }
            id.strip_prefix('c').and_then(|n| n.parse::<usize>().ok()).and_then(|i| bar.items.get(i)).map(|(_, c)| c.clone())
        }).collect()
    })
}

/// Keep the items in step with the app: enabled or not, and the list of recent files.
pub fn sync(facts: Facts, typing: bool, recent: &[String]) {
    key_test_tick();
    BAR.with(|b| {
        let mut b = b.borrow_mut();
        let Some(bar) = b.as_mut() else { return };
        if bar.shown != Some((facts, typing)) {
            for (it, cmd) in &bar.items { it.set_enabled(menu::enabled(cmd, &facts, typing)); }
            bar.shown = Some((facts, typing));
        }
        if bar.recent != recent {
            if let Some(s) = &bar.recent_sub {
                while s.remove_at(0).is_some() {}
                if recent.is_empty() { let _ = s.append(&MenuItem::new("No Recent Files", false, None)); }
                else {
                    for (i, p) in recent.iter().enumerate() {
                        let name = std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let _ = s.append(&MenuItem::with_id(format!("r{i}"), name, true, None));
                    }
                    let _ = s.append(&PredefinedMenuItem::separator());
                    let _ = s.append(&MenuItem::with_id("r-clear", "Clear Menu", true, None));
                }
            }
            bar.recent = recent.to_vec();
        }
        let _ = &bar.menu;
    });
}

/// Move the red, yellow and green buttons so their centres sit on the middle of the top bar (`y` below the window's top edge) with the
/// first one `x` from the left edge. winit leaves them near the top of the window; Electron's `trafficLightPosition` put them in the bar.
/// Cheap: it only moves a button that is not already there, so it can run every frame (a resize or full screen puts them back).
pub fn place_traffic_lights(x: f64, y: f64) {
    use objc2_app_kit::{NSApplication, NSWindowButton};
    use objc2_foundation::{MainThreadMarker, NSPoint};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let windows = unsafe { app.windows() };
    let Some(win) = windows.iter().next() else { return };
    if win.styleMask().contains(objc2_app_kit::NSWindowStyleMask::FullScreen) { return }
    let height = win.frame().size.height;
    let kinds = [NSWindowButton::NSWindowCloseButton, NSWindowButton::NSWindowMiniaturizeButton, NSWindowButton::NSWindowZoomButton];
    for (i, k) in kinds.into_iter().enumerate() {
        let Some(b) = win.standardWindowButton(k) else { continue };
        let Some(sup) = (unsafe { b.superview() }) else { continue };
        let f = unsafe { b.frame() };
        // the button's centre in window coordinates (origin bottom-left), then measured down from the top
        let in_win = unsafe { sup.convertRect_toView(f, None) };
        let centre_from_top = height - (in_win.origin.y + in_win.size.height / 2.0);
        let want_x = x + 20.0 * i as f64;
        let (dx, dy) = (want_x - in_win.origin.x, y - centre_from_top);
        if dx.abs() < 0.5 && dy.abs() < 0.5 { continue }
        unsafe { b.setFrameOrigin(NSPoint::new(f.origin.x + dx, f.origin.y - dy)) };
    }
}

/// Make the dialog window titled `title` a child of the main window, so it stays in front of it (and follows it when it is minimised)
/// without floating over other applications. The main window is the first one the app made.
pub fn attach_dialog(title: &str) {
    use objc2_app_kit::{NSApplication, NSWindowOrderingMode};
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let windows = unsafe { app.windows() };
    let mut it = windows.iter();
    let Some(main) = it.next() else { return };
    for w in it {
        if unsafe { w.parentWindow() }.is_none() && w.isVisible() && w.title().to_string() == title { unsafe { main.addChildWindow_ordered(w, NSWindowOrderingMode::NSWindowAbove) }; break; }
    }
}

/// Put the dialog window titled `title` in the app's own light or dark appearance. Its title bar, its close button and the colour behind
/// the content are drawn by the system from the window's `NSAppearance`, which otherwise follows the *system* setting: a light app on a
/// dark Mac got a dark bar over light content. Called whenever the app's theme changes while the window is open, so it follows both ways.
pub fn set_dialog_appearance(title: &str, dark: bool) {
    use objc2_app_kit::{NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication};
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else { return };
    let name = unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    let Some(look) = NSAppearance::appearanceNamed(name) else { return };
    let app = NSApplication::sharedApplication(mtm);
    let windows = unsafe { app.windows() };
    for w in windows.iter().skip(1) {
        if w.title().to_string() == title { unsafe { w.setAppearance(Some(&look)) }; }
    }
}

/// What the system made of the dialog window titled `title`: the size of its content (without the title bar), the whole window's height,
/// whether the appearance it is actually drawn in is the dark one, and its window number (`screencapture -l` takes a picture of just
/// that window, title bar and all, without disturbing whatever is in front). Used by `CLONEBIO_DIALOG_FACTS=1` to check a dialog's real
/// window from outside egui: the screenshot harness only ever draws the in-window boxes, never these.
pub fn dialog_facts(title: &str) -> Option<(f64, f64, f64, bool, isize)> {
    use objc2_app_kit::{NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication};
    use objc2_foundation::MainThreadMarker;
    let mtm = MainThreadMarker::new()?;
    let app = NSApplication::sharedApplication(mtm);
    let windows = unsafe { app.windows() };
    for w in windows.iter().skip(1) {
        if w.title().to_string() != title || !w.isVisible() { continue }
        let frame = w.frame();
        let content = w.contentRectForFrameRect(frame);
        let dark = unsafe { w.effectiveAppearance().name() }.to_string() == unsafe { NSAppearanceNameDarkAqua }.to_string();
        return Some((content.size.width, content.size.height, frame.size.height, dark, unsafe { w.windowNumber() }));
    }
    None
}

/// Call first thing in `main`: the menu bar's first title and the Dock name come from the bundle's name, or the executable's when there is no
/// bundle (a bare `target/release/clonebio-app` shows "clonebio-app"). Put "CloneBio" in the running process's Info.plist and process name.
/// Hide the whole app, exactly as CloneBio > Hide CloneBio (Cmd+H) does; a click on the Dock icon brings it back.
pub fn hide_app() {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else { return };
    unsafe { NSApplication::sharedApplication(mtm).hide(None) };
}

/// A message box with CloneBio's own icon (the system picks a generic speech bubble when the alert is given none).
/// `warning` picks the caution look of the buttons; the pressed button's position comes back, or `None` when this is not the main thread.
pub fn alert(warning: bool, text: &str, buttons: &[String]) -> Option<usize> {
    use objc2_app_kit::{NSAlert, NSAlertStyle, NSApplication};
    use objc2_foundation::{MainThreadMarker, NSString};
    let mtm = MainThreadMarker::new()?;
    unsafe {
        let a = NSAlert::new(mtm);
        a.setAlertStyle(if warning { NSAlertStyle::Warning } else { NSAlertStyle::Informational });
        let (head, rest) = text.split_once("\n\n").unwrap_or((text, ""));
        a.setMessageText(&NSString::from_str(head));
        if !rest.is_empty() { a.setInformativeText(&NSString::from_str(rest)); }
        if let Some(icon) = NSApplication::sharedApplication(mtm).applicationIconImage() { a.setIcon(Some(&icon)); }
        let names: Vec<&str> = if buttons.is_empty() { vec!["OK"] } else { buttons.iter().map(|s| s.as_str()).collect() };
        for n in names { a.addButtonWithTitle(&NSString::from_str(n)); }
        let r = a.runModal();
        Some((r - 1000).max(0) as usize)
    }
}

static OPENED: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());

/// Files the system asked the app to open (a double-click in Finder, a drop on the Dock icon, Open With), since the last call.
pub fn take_opened() -> Vec<std::path::PathBuf> { std::mem::take(&mut *OPENED.lock().unwrap()) }

extern "C" fn open_file_event(_this: &objc2::runtime::AnyObject, _cmd: objc2::runtime::Sel, _app: &objc2::runtime::AnyObject, name: &objc2_foundation::NSString) -> objc2::runtime::Bool {
    OPENED.lock().unwrap().push(std::path::PathBuf::from(name.to_string()));
    objc2::runtime::Bool::YES
}

/// Without an answer to `application:openFile:` the system refuses a double-clicked file with "CloneBio cannot open files in the ... format".
/// winit's delegate does not answer it, and it is asked before the window exists, so the answer is put on `NSObject` (where any delegate finds it)
/// before the event loop starts; the files are queued for `take_opened`.
pub fn answer_open_file_events() {
    use objc2::{runtime::{AnyClass, Imp}, sel};
    let Some(cls) = AnyClass::get("NSObject") else { return };
    let imp: Imp = unsafe { std::mem::transmute(open_file_event as extern "C" fn(&objc2::runtime::AnyObject, objc2::runtime::Sel, &objc2::runtime::AnyObject, &objc2_foundation::NSString) -> objc2::runtime::Bool) };
    unsafe { objc2::ffi::class_addMethod(cls as *const AnyClass as *mut _, sel!(application:openFile:).as_ptr(), Some(imp), c"c@:@@".as_ptr()); }
}

pub fn set_app_name(name: &str) {
    use objc2::{msg_send, msg_send_id, rc::Retained, runtime::AnyObject};
    use objc2_foundation::{NSBundle, NSProcessInfo, NSString};
    unsafe {
        NSProcessInfo::processInfo().setProcessName(&NSString::from_str(name));
        let info: Option<Retained<AnyObject>> = msg_send_id![&*NSBundle::mainBundle(), infoDictionary];
        if let Some(info) = info {
            let n = NSString::from_str(name);
            for key in ["CFBundleName", "CFBundleDisplayName"] { let _: () = msg_send![&*info, setValue: &*n, forKey: &*NSString::from_str(key)]; }
        }
    }
}
