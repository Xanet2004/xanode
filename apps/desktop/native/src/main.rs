#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use xanode_desktop::{ChatApp, window_options};

fn main() -> eframe::Result {
    if std::env::args().any(|arg| arg == "--start-core") {
        xanode_desktop::start_local_core();
    }
    eframe::run_native(
        "Xanode",
        window_options(),
        Box::new(|cc| Ok(Box::new(ChatApp::new(&cc.egui_ctx)))),
    )
}
