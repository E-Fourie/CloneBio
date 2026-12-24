//! Every shortcut of the Mac menu bar, matched by AppKit itself.
//!
//! The menu bar is built from [`glue::menu::menus`], handed to AppKit, and then each accelerator in that table is pressed — as a real
//! `NSEvent` given to `NSMenu::performKeyEquivalent`, which is the same code that answers a key the person presses. The test asserts the
//! command that ran is the one the table says.
//!
//! It exists because of a fault no unit test could have seen: `muda` writes every key equivalent in LOWER CASE and puts Shift in the
//! modifier mask, and AppKit does not match that. A real ⇧⌘O arrives with the characters "O" and matched nothing, while a plain ⌘O matched
//! the first lower-case "o" item in menu order — `Open Folder…`, which sits above `Open…`. So ⌘O chose a folder, ⇧⌘O did nothing, and every
//! other shifted shortcut was wrong the same way. [`macmenu::fix_shifted_keys`] puts the shifted character back; this is what holds it there
//! when muda is next upgraded.
//!
//! `harness = false`: the menu bar, `NSApplication` and `performKeyEquivalent` are all main-thread only, and the usual test harness runs
//! each test on a thread of its own.

#[cfg(target_os = "macos")]
mod mac {

    use clonebio_app::glue::menu::{self, Accel, Entry};
    use clonebio_app::glue::Cmd;
    use clonebio_app::macmenu;
    use std::collections::HashMap;

    /// The combo string [`macmenu::probe_key`] takes, for one row of the table.
    fn combo(a: &Accel) -> Option<String> {
        use eframe::egui::Key;
        let key = match a.key {
            Key::Comma => "comma".to_string(),
            Key::Slash => "slash".into(),
            k if format!("{k:?}").len() == 1 => format!("{k:?}").to_lowercase(),
            k => format!("{k:?}").strip_prefix("Num")?.to_string(),
        };
        let mut s = String::new();
        if a.ctrl_only { s += "ctrl+"; } else if !a.bare { s += "cmd+"; }
        if a.alt { s += "alt+"; }
        if a.shift { s += "shift+"; }
        Some(s + &key)
    }

    /// Every `(command, accelerator)` of the table, the items the view answers (Undo, Copy…) included: they are menu items with shortcuts too.
    fn table() -> Vec<(Cmd, Accel)> {
        fn walk(es: &[Entry], out: &mut Vec<(Cmd, Accel)>) {
            for e in es {
                match e {
                    Entry::Item(_, c, Some(a), _) => out.push((c.clone(), *a)),
                    Entry::Sub(_, es) => walk(es, out),
                    _ => {}
                }
            }
        }
        let mut out = vec![];
        for (_, es) in menu::menus() { walk(&es, &mut out); }
        out
    }

    pub fn main() {
        let ctx = eframe::egui::Context::default();
        macmenu::install(&ctx);
        assert!(macmenu::active(), "the menu bar did not install: NSApp.mainMenu is empty");

        // several items may share one shortcut (the same command listed in two menus), so a press is right if it reached any command the table
        // gives that shortcut
        let mut want: HashMap<String, Vec<Cmd>> = HashMap::new();
        for (cmd, a) in table() {
            // a shortcut with no Cmd/Ctrl (F1, F11) is not a menu key equivalent AppKit will match here
            if a.bare { continue }
            let Some(c) = combo(&a) else { continue };
            want.entry(c).or_default().push(cmd);
        }
        assert!(want.len() > 25, "only {} shortcuts found; the table did not load", want.len());

        let (mut ok, mut bad) = (0, vec![]);
        for (c, cmds) in &want {
            match macmenu::probe_key(c) {
                None => bad.push(format!("{c}: AppKit would not match it at all")),
                Some((hit, fired)) => {
                    if !hit { bad.push(format!("{c}: no item claimed the key (wanted one of {cmds:?})")); }
                    else if fired.is_empty() { bad.push(format!("{c}: an item claimed the key but ran nothing (wanted one of {cmds:?})")); }
                    else if !fired.iter().any(|f| cmds.contains(f)) { bad.push(format!("{c}: reached {fired:?}, wanted one of {cmds:?}")); }
                    else { ok += 1; }
                }
            }
        }
        assert!(bad.is_empty(), "{} of {} shortcuts reach the wrong command:\n  {}", bad.len(), want.len(), bad.join("\n  "));

        // the two the owner reported, named outright, so a failure says which
        let one = |c: &str| macmenu::probe_key(c).expect("a menu bar").1;
        assert_eq!(one("cmd+o"), vec![Cmd::Open], "Cmd+O must open a file");
        assert_eq!(one("cmd+shift+o"), vec![Cmd::OpenFolder], "Cmd+Shift+O must open a folder");

        println!("{ok} shortcuts reach the command the menu table gives them");
    }

}

// Nothing to test off the Mac (no AppKit): the target still has to have a `main`, as it has no test harness.
fn main() {
    #[cfg(target_os = "macos")]
    mac::main();
}
