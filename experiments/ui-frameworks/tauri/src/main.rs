#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ui_study_common::{FrameStats, Scenario, mark_ready, write_frame_stats};

#[tauri::command]
fn benchmark_scenario() -> Scenario {
    Scenario::from_env()
}

#[tauri::command]
fn benchmark_ready() {
    mark_ready();
}

#[tauri::command]
fn benchmark_metrics(metrics: FrameStats) {
    write_frame_stats(&metrics);
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            benchmark_scenario,
            benchmark_ready,
            benchmark_metrics
        ])
        .run(tauri::generate_context!())
        .expect("start research client");
}
