pub mod auth;
pub mod certificate;
pub mod commands;
pub mod db;
pub mod excel;
pub mod excel_importer;
pub mod invoice;
pub mod invoice_cloud_sync;
pub mod optimizer;
pub mod tax_report;

use commands::*;
use invoice_cloud_sync::CloudSessionState;
use std::path::Path;
use std::sync::Mutex;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (db_path, archive_dir) = db::get_default_paths();
    let cert_assets_dir = db_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("cert_assets");
    let conn = db::init_db_with_migration(&db_path, true).expect("failed to initialize sqlite database");

    let app_state = AppState {
        db: Mutex::new(conn),
        db_path,
        archive_dir,
        cert_assets_dir,
        current_user: Mutex::new(None),
        cloud_session: Mutex::new(CloudSessionState::default()),
    };

    tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            // Optimizer
            pick_excel_file,
            pick_save_file,
            analyze_excel,
            solve_subset,
            export_excel,
            // Auth
            auth_login,
            auth_logout,
            auth_list_users,
            auth_create_user,
            auth_update_pin,
            auth_delete_user,
            // Transactions & Ledger
            get_transactions,
            get_room_reservations,
            add_transaction,
            update_transaction,
            delete_transaction,
            update_room_reservation,
            delete_room_reservation,
            export_room_reservations_excel,
            get_origin_reference_list,
            delete_period_transactions,
            clean_duplicate_transactions,
            get_available_months,
            // Tax Report
            get_tax_recap,
            get_tourism_report,
            export_tourism_report_pdf,
            print_report,
            render_tax_report_svg,
            export_tax_report_pdf,
            set_window_title,
            preview_import_file,
            import_excel_file,
            get_import_logs,
            download_excel_template,
            // Units
            get_units,
            add_unit,
            update_unit,
            // Settings
            get_settings,
            update_settings,
            // Storage & Backup
            get_storage_info,
            backup_database_dialog,
            restore_database_dialog,
            // Training Certificates
            get_certificates,
            get_certificate_years,
            get_next_certificate_no,
            create_certificate,
            update_certificate,
            set_certificate_status,
            delete_certificate,
            preview_certificate_svg,
            export_certificate_pdf,
            export_certificate_png,
            get_certificate_settings,
            update_certificate_settings,
            upload_certificate_asset,
            clear_certificate_asset,
            print_certificate,
            get_departments,
            save_department,
            delete_department,
            get_program_types,
            save_program_type,
            delete_program_type,
            // Invoices
            get_invoices,
            get_invoice_detail,
            get_invoice_years,
            get_next_invoice_no,
            create_invoice,
            update_invoice,
            set_invoice_status,
            delete_invoice,
            preview_invoice_svg,
            export_invoice_pdf,
            print_invoice,
            get_invoice_settings,
            update_invoice_settings,
            get_invoice_holds,
            save_invoice_hold,
            delete_invoice_hold,
            get_invoice_catalog_items,
            save_invoice_catalog_item,
            delete_invoice_catalog_item,
            get_invoice_bank_accounts,
            save_invoice_bank_account,
            delete_invoice_bank_account,
            // Invoice Cloud Sync, Migration, Assets & Cloud Users
            get_invoice_cloud_status,
            configure_invoice_cloud,
            test_invoice_cloud_connection,
            invoice_cloud_login,
            invoice_cloud_logout,
            get_local_invoice_migration_summary,
            migrate_local_invoices_to_cloud,
            backup_invoice_cloud_dialog,
            restore_invoice_cloud_dialog,
            get_invoice_cloud_settings,
            update_invoice_cloud_settings,
            upload_invoice_cloud_asset,
            clear_invoice_cloud_asset,
            invoice_cloud_list_users,
            invoice_cloud_create_user,
            invoice_cloud_delete_user,
            invoice_cloud_change_pin,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
