// no console window next to the app
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use excalidraw_rs::app::{App, default_data_dir};

fn main() -> eframe::Result {
    #[cfg(target_os = "linux")]
    excalidraw_rs::appimage::begin();
    let first = std::env::args_os().nth(1);
    if first.as_ref().is_some_and(|a| a == "--mcp") {
        // for AI apps, without a window of its own
        if let Some(d) = default_data_dir()
            && let Err(e) = excalidraw_rs::mcp::serve(&d)
        {
            eprintln!("{e}");
        }
        return Ok(());
    }
    let data_dir = default_data_dir();
    let mut drawings: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    if !excalidraw_rs::single::is_first(data_dir.as_deref(), &drawings) {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    excalidraw_rs::appimage::fill_in_libraries();
    #[cfg(target_os = "linux")]
    excalidraw_rs::files::failure::listen();
    let open = (!drawings.is_empty()).then(|| drawings.remove(0));
    // the Dock shows it large
    let size = if cfg!(target_os = "macos") { 512 } else { 64 };
    let icon = excalidraw_rs::icons::app_icon(size);
    let icon = egui::IconData { width: size, height: size, rgba: icon.take_demultiplied() };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([680.0, 420.0])
            .with_icon(icon)
            // what Linux knows its windows by
            .with_app_id("excalidraw-rs")
            // on Windows it goes later, and leaves its frame. A Mac's has its buttons
            .with_decorations(!cfg!(target_os = "linux"))
            .with_drag_and_drop(true),
        // the other one, which uses Direct3D or Metal, gives a black window in VirtualBox
        #[cfg(target_os = "linux")]
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let start: eframe::AppCreator<'_> = Box::new(|cc| {
        let mut app = App::new(&cc.egui_ctx, data_dir.clone(), open);
        for p in drawings {
            app.open_path(&cc.egui_ctx, &p);
        }
        app.later_starts = excalidraw_rs::single::listen(cc, &cc.egui_ctx, data_dir.as_deref());
        app.updates = excalidraw_rs::update::Updates::new();
        app.own_title_bar = excalidraw_rs::window::remove_title_bar(cc, &cc.egui_ctx);
        #[cfg(target_os = "linux")]
        excalidraw_rs::alt::connect(cc);
        #[cfg(target_os = "macos")]
        excalidraw_rs::delegate::connect(&cc.egui_ctx);
        Ok(Box::new(app))
    });
    #[cfg(target_os = "macos")]
    return excalidraw_rs::delegate::run("Excalidraw RS", options, start);
    #[cfg(not(target_os = "macos"))]
    eframe::run_native("Excalidraw RS", options, start)
}
