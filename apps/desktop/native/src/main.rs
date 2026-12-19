#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use xanode_desktop::{HealthApp, window_options};

fn main() -> eframe::Result {
    eframe::run_native(
        "Xanode",
        window_options(),
        Box::new(|cc| Ok(Box::new(HealthApp::new(&cc.egui_ctx)))),
    )
}
