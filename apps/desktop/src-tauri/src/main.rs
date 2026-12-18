#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(_error) = tauri::Builder::default().run(tauri::generate_context!()) {
        eprintln!("Unable to start the Xanode desktop client");
        std::process::exit(1);
    }
}
