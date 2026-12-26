mod dialogs;
mod i18n;
mod icon;
mod manager;
mod model;
mod storage;
mod ui;
mod validator;
mod wget_runner;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id("tetherust")
        .with_title("tetherust")
        .with_inner_size([1120.0, 740.0])
        .with_min_inner_size([900.0, 540.0]);
    if let Some(app_icon) = icon::load_window_icon() {
        viewport = viewport.with_icon(app_icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "tetherust",
        options,
        Box::new(|cc| Ok(Box::new(ui::TetherustApp::new(cc)))),
    )
}
