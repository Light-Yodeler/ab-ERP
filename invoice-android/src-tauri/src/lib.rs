pub mod pdf_bridge;
pub mod state;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let cache_dir = app.path().app_cache_dir()?;
            let app_state = state::AndroidAppState::new(config_dir, cache_dir)
                .map_err(|e| std::io::Error::other(e))?;
            app.manage(app_state);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Anda Invoice application");
}
