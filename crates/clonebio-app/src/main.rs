//! CloneBio desktop app entry point.
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]
use clonebio_app::{demo, native_options, App};

fn main() -> eframe::Result {
    #[cfg(target_os = "macos")]
    clonebio_app::macmenu::set_app_name("CloneBio");
    #[cfg(feature = "screenshots")]
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(a) = clonebio_app::screenshot::parse(&args) { let s = clonebio_app::screenshot::state_for(&a.view); return clonebio_app::screenshot::run(a, s); }
    }
    // Dialogs are real OS windows (the screenshot harness above keeps them in the main window).
    clonebio_app::widgets::set_native_dialogs(true);
    // The shell on its own for now: the sample bench so there is something to look at until real file opening exists.
    // CLONEBIO_SCENE=<demo scene name> (CLONEBIO_DARK=1, CLONEBIO_SIZE=WxH) starts the real, native-scale window in that demo state, so a real
    // window can be captured for any view with `screencapture -l` (the offscreen harness is not the owner's window).
    let scene = std::env::var("CLONEBIO_SCENE").ok();
    let mut state = if let Some(c) = scene.as_deref().and_then(demo::by_name) { c } else if std::env::args().any(|a| a == "--demo") { demo::workspace() } else { demo::welcome() };
    if scene.is_some() { state.theme_mode = if std::env::var_os("CLONEBIO_DARK").is_some() { clonebio_app::theme::ThemeMode::Dark } else { clonebio_app::theme::ThemeMode::Light }; }
    clonebio_app::views::register_all(&mut state);
    // CLONEBIO_OPEN=settings|help|keys|rename|note opens that dialog at start, and =open|open-folder|save-as the system's own file panel
    // a second later (for checking the dialog windows without typing; CLONEBIO_DIALOG_FACTS=1 then prints the size and light/dark of the
    // window the system made of it). The file panels are raised from `glue::frame`, not here: see `glue::startup_cmd`.
    match std::env::var("CLONEBIO_OPEN").as_deref() {
        Ok("settings") => state.glue.modal = Some(clonebio_app::glue::Modal::Settings(clonebio_app::glue::dialogs::SettingsState::new(&state))),
        Ok("help") => state.glue.modal = Some(clonebio_app::glue::Modal::Help { topic: 0, query: String::new() }),
        Ok("keys") => state.glue.modal = Some(clonebio_app::glue::Modal::Shortcuts),
        Ok("rename") | Ok("bench") => { let b = state.benches[0].clone(); state.glue.modal = Some(clonebio_app::glue::Modal::Bench { id: b.id, text: b.name, color: b.color }) }
        Ok("note") => state.glue.modal = Some(clonebio_app::glue::Modal::Note { tab: Default::default(), text: String::new(), items: vec![] }),
        Ok("palette") => state.palette_open = true,
        _ => {}
    }
    if !std::env::args().any(|a| a == "--demo") && scene.is_none() {
        let args: Vec<String> = std::env::args().collect();
        clonebio_app::glue::init(&mut state, std::sync::Arc::new(clonebio_app::native::Native::system()), &args);
    }
    // Test aids for checking the real window: CLONEBIO_THEME=light|dark forces the theme, CLONEBIO_SIZE=WxH the inner size.
    match std::env::var("CLONEBIO_THEME").as_deref() { Ok("light") => state.theme_mode = clonebio_app::theme::ThemeMode::Light, Ok("dark") => state.theme_mode = clonebio_app::theme::ThemeMode::Dark, _ => {} }
    let mut opts = native_options();
    if let Some((w, h)) = std::env::var("CLONEBIO_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)))) { opts.viewport = opts.viewport.with_inner_size([w, h]); }
    #[cfg(target_os = "macos")]
    clonebio_app::macmenu::answer_open_file_events();
    let result = eframe::run_native("CloneBio", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, state)))));
    if let Err(e) = &result { report_start_failure(e); }
    result
}

/// The window could not be opened (typically: no graphics driver with OpenGL 2.0, as in some virtual machines, Remote Desktop sessions and
/// PCs without a driver). A Windows release build has no console, so without this the program would just vanish.
fn report_start_failure(e: &eframe::Error) {
    let detail = e.to_string();
    let hint = if detail.contains("opengl") || detail.contains("OpenGL") || detail.contains("glutin") || detail.contains("pixel format") {
        "CloneBio draws its window with OpenGL 2.0 or newer, and this computer is not offering that. This usually means the graphics driver is missing or too old (or the program is running in a remote desktop session or a virtual machine without graphics acceleration). Installing or updating the graphics driver from the PC maker or the graphics card maker, or running CloneBio directly on the computer instead of over Remote Desktop, normally fixes it."
    } else {
        "CloneBio could not open its window."
    };
    eprintln!("CloneBio could not start: {detail}");
    #[cfg(any(target_os = "macos", windows))]
    if std::env::var_os("CLONEBIO_NO_DIALOG").is_none() {   // the install test on a machine with no screen sets this
        let _ = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("CloneBio could not start")
            .set_description(format!("{hint}\n\nDetails: {detail}")).set_buttons(rfd::MessageButtons::Ok).show();
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = hint;
}
