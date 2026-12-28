// no console window next to the app
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use excalidraw_rs::app::{App, default_data_dir};

fn main() -> eframe::Result {
    #[cfg(not(windows))]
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
    #[cfg(not(windows))]
    excalidraw_rs::appimage::fill_in_libraries();
    #[cfg(not(windows))]
    excalidraw_rs::files::failure::listen();
    let open = (!drawings.is_empty()).then(|| drawings.remove(0));
    let icon = excalidraw_rs::icons::app_icon(64);
    let icon = egui::IconData { width: 64, height: 64, rgba: icon.take_demultiplied() };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([680.0, 420.0])
            .with_icon(icon)
            // what Linux knows its windows by
            .with_app_id("excalidraw-rs")
            // on Windows it goes later, and leaves its frame
            .with_decorations(cfg!(windows))
            .with_drag_and_drop(true),
        // the other one gives a black window in VirtualBox
        #[cfg(not(windows))]
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Excalidraw RS",
        options,
        Box::new(|cc| {
            let mut app = App::new(&cc.egui_ctx, data_dir.clone(), open);
            for p in drawings {
                app.open_path(&cc.egui_ctx, &p);
            }
            app.later_starts = excalidraw_rs::single::listen(cc, &cc.egui_ctx, data_dir.as_deref());
            app.updates = excalidraw_rs::update::Updates::new();
            app.own_title_bar = excalidraw_rs::window::remove_title_bar(cc, &cc.egui_ctx);
            #[cfg(not(windows))]
            excalidraw_rs::alt::connect(cc);
            Ok(Box::new(app))
        }),
    )
}
