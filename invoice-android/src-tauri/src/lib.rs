pub mod commands;
pub mod pdf_bridge;
pub mod state;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let share_pdf_plugin = tauri::plugin::Builder::<tauri::Wry, ()>::new("share-pdf")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle =
                    api.register_android_plugin("com.andabungalows.invoice", "SharePdfPlugin")?;
                app.manage(pdf_bridge::SharePdfHandle(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build();

    tauri::Builder::default()
        .plugin(share_pdf_plugin)
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let cache_dir = app.path().app_cache_dir()?;
            let app_state = state::AndroidAppState::new(config_dir, cache_dir)
                .map_err(|e| std::io::Error::other(e))?;
            app.manage(app_state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_cloud_config,
            commands::set_cloud_server_url,
            commands::test_cloud_connection,
            commands::restore_cloud_session,
            commands::cloud_login,
            commands::cloud_logout,
            commands::cloud_change_pin,
            commands::cloud_list_users,
            commands::cloud_create_user,
            commands::cloud_delete_user,
            commands::get_invoices,
            commands::get_invoice_detail,
            commands::get_invoice_years,
            commands::get_next_invoice_no,
            commands::create_invoice,
            commands::update_invoice,
            commands::set_invoice_status,
            commands::delete_invoice,
            commands::get_invoice_holds,
            commands::save_invoice_hold,
            commands::delete_invoice_hold,
            commands::get_invoice_catalog_items,
            commands::save_invoice_catalog_item,
            commands::delete_invoice_catalog_item,
            commands::get_invoice_bank_accounts,
            commands::save_invoice_bank_account,
            commands::delete_invoice_bank_account,
            commands::get_invoice_settings,
            commands::update_invoice_settings,
            commands::upload_invoice_asset,
            commands::clear_invoice_asset,
            commands::preview_invoice_svg,
            commands::save_invoice_pdf,
            commands::share_invoice_pdf,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Anda Invoice application");
}
