use crate::auth::{self, UserProfile};
use crate::certificate::{
    self, CertificatePreviewInput, CertificateRenderData, CertificateSettingsPayload,
};
use crate::db::{
    self, DepartmentInput, DepartmentRow, ImportLogRow, PaginatedCertificates,
    PaginatedRoomReservations, PaginatedTransactions, ProgramTypeInput, ProgramTypeRow,
    RoomReservationUpdate, StorageInfo, TrainingCertificateInput, TrainingCertificateRow, UnitRow,
};
use crate::excel::{
    analyze_excel_file, export_room_reservations_to_excel, export_solution_to_excel,
    ExcelAnalysis, ALL_WORLD_COUNTRIES, INDONESIAN_REGIONS,
};
use crate::excel_importer::{import_excel, preview_excel_import, ImportOptions, ImportPreview, ImportResult};
use crate::invoice::{
    self, InvoiceBankAccountInput, InvoiceBankAccountRow, InvoiceCatalogItemInput,
    InvoiceCatalogItemRow, InvoiceHoldInput, InvoiceHoldRow, InvoiceInput, InvoicePreviewInput,
    InvoiceRenderData, InvoiceRow, InvoiceSettingsPayload, PaginatedInvoices,
};
use crate::invoice_cloud_sync::{
    build_local_migration_payload, build_local_migration_summary, build_render_data_with_cloud,
    cloud_url_from_settings, is_cloud_enabled, validate_cloud_image_file, CloudSessionState,
    InvoiceCloudStatus, LocalMigrationSummary,
};
use crate::optimizer::{solve_subset as run_solver, SolverOptions, SolverResult, TransactionItem};
use crate::tax_report::{
    generate_tax_recap, generate_tourism_report, TaxRecapReport, TourismFormReport,
};
use invoice_core::cloud_client::InvoiceCloudClient;
use invoice_core::models::{
    CloudBackupCounts, CloudBackupSnapshot, CloudHealthResponse, CloudSettingsResponse,
    CloudUserProfile, CreateUserInput, MigrationReport, UpdateInvoiceSettingsInput,
    CLOUD_BACKUP_FORMAT, CLOUD_BACKUP_VERSION,
};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::State;

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
    pub db_path: PathBuf,
    pub archive_dir: PathBuf,
    pub cert_assets_dir: PathBuf,
    pub current_user: Mutex<Option<UserProfile>>,
    pub cloud_session: Mutex<CloudSessionState>,
}

fn require_authenticated_state(state: &AppState) -> Result<UserProfile, String> {
    state
        .current_user
        .lock()
        .map_err(|e| e.to_string())?
        .clone()
        .ok_or_else(|| "Sesi belum masuk: silakan login terlebih dahulu.".to_string())
}

fn require_admin_id_state(state: &AppState) -> Result<i64, String> {
    let user_guard = state.current_user.lock().map_err(|e| e.to_string())?;
    match user_guard.as_ref() {
        Some(u) if u.role == "admin" => Ok(u.id),
        _ => Err("Akses ditolak: tindakan ini hanya dapat dilakukan oleh Administrator.".to_string()),
    }
}

fn require_admin_state(state: &AppState) -> Result<(), String> {
    require_admin_id_state(state).map(|_| ())
}

fn require_authenticated(state: &State<'_, AppState>) -> Result<UserProfile, String> {
    require_authenticated_state(state)
}

fn require_admin_id(state: &State<'_, AppState>) -> Result<i64, String> {
    require_admin_id_state(state)
}

fn require_admin(state: &State<'_, AppState>) -> Result<(), String> {
    require_admin_state(state)
}

fn sanitize_filename_segment(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | ' ' => '_',
            _ => c,
        })
        .collect();
    if cleaned.is_empty() {
        "Data".to_string()
    } else {
        cleaned
    }
}

// ==========================================
// File Dialogs & Optimizer Commands
// ==========================================

#[tauri::command]
pub fn pick_excel_file() -> Result<Option<String>, String> {
    let file = rfd::FileDialog::new()
        .add_filter("Excel Workbook (*.xlsx, *.xls, *.xlsm)", &["xlsx", "xls", "xlsm"])
        .add_filter("Semua Berkas (*.*)", &["*"])
        .pick_file();
    Ok(file.map(|f| f.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn pick_save_file(default_name: Option<String>) -> Result<Option<String>, String> {
    let mut dialog = rfd::FileDialog::new()
        .add_filter("Excel Workbook (*.xlsx)", &["xlsx"]);
    if let Some(name) = default_name {
        dialog = dialog.set_file_name(&name);
    }
    let file = dialog.save_file();
    Ok(file.map(|f| f.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn analyze_excel(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<ExcelAnalysis, String> {
    require_authenticated(&state)?;
    analyze_excel_file(&file_path)
}

const MAX_SOLVER_ITEMS: usize = 5_000;
static PRINT_IN_FLIGHT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

struct PrintInFlightGuard;

impl PrintInFlightGuard {
    fn try_acquire() -> Option<Self> {
        PRINT_IN_FLIGHT
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .ok()
            .map(|_| Self)
    }
}

impl Drop for PrintInFlightGuard {
    fn drop(&mut self) {
        PRINT_IN_FLIGHT.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[tauri::command]
pub fn solve_subset(
    state: State<'_, AppState>,
    items: Vec<TransactionItem>,
    options: SolverOptions,
) -> Result<SolverResult, String> {
    require_authenticated(&state)?;
    if items.len() > MAX_SOLVER_ITEMS {
        return Err(format!(
            "Jumlah baris solver ({}) melebihi batas maksimum {} baris.",
            items.len(),
            MAX_SOLVER_ITEMS
        ));
    }
    run_solver(&items, &options)
        .ok_or_else(|| "Gagal menemukan kombinasi subset yang memenuhi kriteria.".to_string())
}

#[tauri::command]
pub fn export_excel(
    state: State<'_, AppState>,
    source_path: String,
    destination_path: String,
    items: Vec<TransactionItem>,
    selected_indices: Vec<usize>,
) -> Result<String, String> {
    require_authenticated(&state)?;
    export_solution_to_excel(&source_path, &destination_path, &items, &selected_indices)
}

// ==========================================
// Authentication Commands
// ==========================================

fn clear_cloud_session(state: &AppState) {
    if let Ok(mut guard) = state.cloud_session.lock() {
        *guard = CloudSessionState::default();
    }
}

fn clear_cloud_session_if_unauthorized(state: &AppState, client: &InvoiceCloudClient) {
    if client.last_http_status() != Some(401) {
        return;
    }
    let Some(used_token) = client.token() else {
        return;
    };
    if let Ok(mut guard) = state.cloud_session.lock() {
        if guard.token.as_deref() == Some(used_token) {
            *guard = CloudSessionState::default();
        }
    }
}

pub fn auth_login_inner(
    state: &AppState,
    username: &str,
    pin: &str,
) -> Result<UserProfile, String> {
    let (profile, settings) = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        let profile = auth::authenticate(&conn, username, pin)?;
        let settings = db::get_settings(&conn)?;
        (profile, settings)
    };
    let login_user_id = profile.id;
    {
        let mut current_user = state.current_user.lock().map_err(|e| e.to_string())?;
        *current_user = Some(profile.clone());
    }
    clear_cloud_session(state);

    if is_cloud_enabled(&settings) {
        let cloud_url = cloud_url_from_settings(&settings);
        if !cloud_url.is_empty() {
            if let Ok(mut client) = InvoiceCloudClient::new(cloud_url, None) {
                if let Ok(resp) = client.login(username.trim(), pin) {
                    let cur_guard = state.current_user.lock().map_err(|e| e.to_string())?;
                    if cur_guard.as_ref().map(|u| u.id) == Some(login_user_id) {
                        if let Ok(mut guard) = state.cloud_session.lock() {
                            guard.token = Some(resp.token);
                            guard.user = Some(resp.user);
                            guard.cached_settings = None;
                        }
                    }
                }
            }
        }
    }

    Ok(profile)
}

fn revoke_cloud_session_best_effort(state: &AppState) {
    let Ok((cloud_enabled, cloud_url)) = load_cloud_mode(state) else {
        return;
    };
    if !cloud_enabled || cloud_url.trim().is_empty() {
        return;
    }
    let token = state
        .cloud_session
        .lock()
        .ok()
        .and_then(|guard| guard.token.clone());
    let Some(tok) = token else {
        return;
    };
    if let Ok(mut client) = InvoiceCloudClient::new(cloud_url, Some(tok)) {
        let _ = client.logout();
    }
}

pub fn auth_logout_inner(state: &AppState) -> Result<(), String> {
    revoke_cloud_session_best_effort(state);
    {
        let mut current_user = state.current_user.lock().map_err(|e| e.to_string())?;
        *current_user = None;
    }
    clear_cloud_session(state);
    Ok(())
}

#[tauri::command]
pub fn auth_login(
    state: State<'_, AppState>,
    username: String,
    pin: String,
) -> Result<UserProfile, String> {
    auth_login_inner(&state, &username, &pin)
}

#[tauri::command]
pub fn auth_logout(state: State<'_, AppState>) -> Result<(), String> {
    auth_logout_inner(&state)
}

#[tauri::command]
pub fn auth_list_users(state: State<'_, AppState>) -> Result<Vec<UserProfile>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    auth::list_users(&conn)
}

#[tauri::command]
pub fn auth_create_user(
    state: State<'_, AppState>,
    username: String,
    pin: String,
    full_name: String,
    role: String,
) -> Result<UserProfile, String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    auth::create_user(&conn, &username, &pin, &full_name, &role)
}

#[tauri::command]
pub fn auth_update_pin(
    state: State<'_, AppState>,
    user_id: i64,
    current_pin: Option<String>,
    new_pin: String,
    is_admin_override: bool,
) -> Result<(), String> {
    let caller = state
        .current_user
        .lock()
        .map_err(|e| e.to_string())?
        .clone()
        .ok_or_else(|| "Sesi belum masuk: silakan login terlebih dahulu.".to_string())?;
    let is_admin = caller.role == "admin";
    if !is_admin && caller.id != user_id {
        return Err("Akses ditolak: Anda hanya dapat mengubah PIN akun Anda sendiri.".to_string());
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    auth::update_user_pin(
        &conn,
        user_id,
        current_pin.as_deref(),
        &new_pin,
        is_admin_override && is_admin,
    )
}

#[tauri::command]
pub fn auth_delete_user(
    state: State<'_, AppState>,
    target_user_id: i64,
    current_user_id: Option<i64>,
) -> Result<(), String> {
    let _ = current_user_id;
    let admin_id = require_admin_id(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    auth::delete_user(&conn, target_user_id, admin_id)
}

// ==========================================
// Transactions & Ledger Commands
// ==========================================

#[tauri::command]
pub fn get_transactions(
    state: State<'_, AppState>,
    unit: Option<String>,
    month: Option<String>,
    search: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
) -> Result<PaginatedTransactions, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_paginated_transactions(
        &conn,
        unit.as_deref(),
        month.as_deref(),
        search.as_deref(),
        page.unwrap_or(1),
        page_size.unwrap_or(25),
    )
}

#[tauri::command]
pub fn get_room_reservations(
    state: State<'_, AppState>,
    unit: Option<String>,
    month: Option<String>,
    search: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
) -> Result<PaginatedRoomReservations, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_paginated_room_reservations(
        &conn,
        unit.as_deref(),
        month.as_deref(),
        search.as_deref(),
        page.unwrap_or(1),
        page_size.unwrap_or(25),
    )
}

#[tauri::command]
pub fn add_transaction(
    state: State<'_, AppState>,
    unit: String,
    date: String,
    amount: f64,
    notes: Option<String>,
    source_file: Option<String>,
) -> Result<i64, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::add_transaction(
        &conn,
        &unit,
        &date,
        amount,
        notes.as_deref(),
        source_file.as_deref(),
    )
}

#[tauri::command]
pub fn update_transaction(
    state: State<'_, AppState>,
    id: i64,
    unit: String,
    date: String,
    amount: f64,
    notes: Option<String>,
) -> Result<(), String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::update_transaction(&conn, id, &unit, &date, amount, notes.as_deref())
}

#[tauri::command]
pub fn delete_transaction(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_transaction(&conn, id)
}

#[tauri::command]
pub fn update_room_reservation(
    state: State<'_, AppState>,
    payload: RoomReservationUpdate,
) -> Result<(), String> {
    require_admin(&state)?;
    let mut conn = state.db.lock().map_err(|e| e.to_string())?;
    db::update_room_reservation(&mut conn, &payload)
}

#[tauri::command]
pub fn delete_room_reservation(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    require_admin(&state)?;
    let mut conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_room_reservation(&mut conn, id)
}

#[tauri::command]
pub fn export_room_reservations_excel(
    state: State<'_, AppState>,
    unit: Option<String>,
    month: Option<String>,
) -> Result<String, String> {
    require_authenticated(&state)?;
    let unit_filter = unit
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(|s| s.to_string());
    let month_filter = month
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(|s| s.to_string());

    let rows = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::get_room_reservations(&conn, unit_filter.as_deref(), month_filter.as_deref())?
    };

    if rows.is_empty() {
        return Err("Tidak ada data reservasi 13 kolom untuk diekspor pada filter ini.".to_string());
    }

    let unit_label = sanitize_filename_segment(unit_filter.as_deref().unwrap_or("Semua_Unit"));
    let month_label = sanitize_filename_segment(month_filter.as_deref().unwrap_or("Semua_Periode"));
    let default_name = format!("Rekap_Tamu_13Kolom_{}_{}.xlsx", unit_label, month_label);

    let dialog = rfd::FileDialog::new()
        .add_filter("Excel Workbook (*.xlsx)", &["xlsx"])
        .set_file_name(&default_name)
        .save_file();

    let target_path = match dialog {
        Some(p) => p,
        None => return Ok("Ekspor dibatalkan oleh pengguna.".to_string()),
    };

    export_room_reservations_to_excel(&rows, &target_path)
}

#[derive(Debug, Clone, Serialize)]
pub struct OriginReferenceList {
    pub domestic_regions: Vec<&'static str>,
    pub world_countries: Vec<&'static str>,
}

#[tauri::command]
pub fn get_origin_reference_list() -> OriginReferenceList {
    OriginReferenceList {
        domestic_regions: INDONESIAN_REGIONS.to_vec(),
        world_countries: ALL_WORLD_COUNTRIES.to_vec(),
    }
}

#[tauri::command]
pub fn delete_period_transactions(
    state: State<'_, AppState>,
    unit: String,
    start_date: String,
    end_date: String,
) -> Result<usize, String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_period_transactions(&conn, &unit, &start_date, &end_date)
}

#[tauri::command]
pub fn clean_duplicate_transactions(
    state: State<'_, AppState>,
    unit: Option<String>,
) -> Result<usize, String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::clean_duplicate_transactions(&conn, unit.as_deref())
}

#[tauri::command]
pub fn get_available_months(
    state: State<'_, AppState>,
    unit: Option<String>,
) -> Result<Vec<String>, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_available_months(&conn, unit.as_deref())
}

// ==========================================
// Tax Recapitulation Report Commands
// ==========================================

#[tauri::command]
pub fn get_tax_recap(
    state: State<'_, AppState>,
    unit: String,
    month: String,
) -> Result<TaxRecapReport, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    generate_tax_recap(&conn, &unit, &month)
}

#[tauri::command]
pub fn get_tourism_report(
    state: State<'_, AppState>,
    unit: String,
    month: String,
    room_capacity: Option<i64>,
) -> Result<TourismFormReport, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    generate_tourism_report(&conn, &unit, &month, room_capacity.unwrap_or(14))
}

// ==========================================
// Excel Importer & Log Commands
// ==========================================

#[tauri::command]
pub fn import_excel_file(
    state: State<'_, AppState>,
    file_path: String,
    options: ImportOptions,
) -> Result<ImportResult, String> {
    if options.mode == "skip_duplicates" {
        let has_session = state
            .current_user
            .lock()
            .map_err(|e| e.to_string())?
            .is_some();
        if !has_session {
            return Err("Sesi belum masuk: silakan login terlebih dahulu.".to_string());
        }
    } else {
        require_admin(&state)?;
    }
    let mut conn = state.db.lock().map_err(|e| e.to_string())?;
    import_excel(&mut conn, &file_path, &state.archive_dir, options)
}
#[tauri::command]
pub fn preview_import_file(
    state: State<'_, AppState>,
    file_path: String,
    target_unit: Option<String>,
) -> Result<ImportPreview, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    preview_excel_import(&conn, &file_path, target_unit)
}


#[tauri::command]
pub fn get_import_logs(
    state: State<'_, AppState>,
    unit: Option<String>,
) -> Result<Vec<ImportLogRow>, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_import_logs(&conn, unit.as_deref())
}

#[tauri::command]
pub fn download_excel_template(unit: Option<String>) -> Result<String, String> {
    let u = sanitize_filename_segment(&unit.unwrap_or_else(|| "Bungalows".to_string()));
    let default_name = format!("Template_Import_Pendapatan_{}.xlsx", u);

    let dialog = rfd::FileDialog::new()
        .add_filter("Excel Workbook (*.xlsx)", &["xlsx"])
        .set_file_name(&default_name)
        .save_file();

    let target_path = match dialog {
        Some(p) => p,
        None => return Ok("Pengunduhan template dibatalkan oleh pengguna.".to_string()),
    };

    crate::excel::generate_import_template(&u, &target_path)?;

    Ok(format!(
        "Template Excel berhasil disimpan ke: {}",
        target_path.display()
    ))
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct CgPoint {
    x: f64,
    y: f64,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct CgSize {
    width: f64,
    height: f64,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct CgRect {
    origin: CgPoint,
    size: CgSize,
}

#[cfg(target_os = "macos")]
unsafe impl objc2::Encode for CgPoint {
    const ENCODING: objc2::Encoding = objc2::Encoding::Struct(
        "CGPoint",
        &[objc2::Encoding::Double, objc2::Encoding::Double],
    );
}

#[cfg(target_os = "macos")]
unsafe impl objc2::Encode for CgSize {
    const ENCODING: objc2::Encoding = objc2::Encoding::Struct(
        "CGSize",
        &[objc2::Encoding::Double, objc2::Encoding::Double],
    );
}

#[cfg(target_os = "macos")]
unsafe impl objc2::Encode for CgRect {
    const ENCODING: objc2::Encoding =
        objc2::Encoding::Struct("CGRect", &[CgPoint::ENCODING, CgSize::ENCODING]);
}

fn run_print_with_margins(
    window: tauri::WebviewWindow,
    title: Option<String>,
    margin_pts: f64,
    landscape: bool,
) -> Result<(), String> {
    let Some(print_guard) = PrintInFlightGuard::try_acquire() else {
        return Ok(());
    };
    if let Some(t) = &title {
        let _ = window.set_title(t);
    }
    #[cfg(target_os = "macos")]
    {
        return window
            .with_webview(move |platform_webview| {
                let _guard = print_guard;
                use objc2::msg_send;
                use objc2::rc::{autoreleasepool, Retained};
                use objc2::runtime::{AnyClass, AnyObject, Sel};
                use std::ffi::{c_void, CStr};

                autoreleasepool(|_| {
                    let _ = objc2::exception::catch(std::panic::AssertUnwindSafe(|| {
                        let webview = platform_webview.inner() as *mut AnyObject;
                        let ns_window = platform_webview.ns_window() as *mut AnyObject;
                        if webview.is_null() || ns_window.is_null() {
                            return;
                        }

                        let Ok(cls_name) = CStr::from_bytes_with_nul(b"NSPrintInfo\0") else {
                            return;
                        };
                        let Some(print_info_cls) = AnyClass::get(cls_name) else {
                            return;
                        };
                        let Some(print_op_cls) = CStr::from_bytes_with_nul(b"NSPrintOperation\0")
                            .ok()
                            .and_then(|c| AnyClass::get(c))
                        else {
                            return;
                        };

                        // SAFETY: `with_webview` runs this closure on AppKit's main thread inside an
                        // autoreleasepool and Obj-C exception boundary. Checking selector availability
                        // and active NSPrintOperation / attachedSheet prevents WKWebView print deadlocks
                        // and `NSPrintOperationExistsException`.
                        unsafe {
                            let responds: bool = msg_send![
                                webview,
                                respondsToSelector: objc2::sel!(printOperationWithPrintInfo:)
                            ];
                            if !responds {
                                return;
                            }

                            let attached: Option<&AnyObject> = msg_send![ns_window, attachedSheet];
                            if attached.is_some() {
                                return;
                            }

                            let active_op: Option<&AnyObject> =
                                msg_send![print_op_cls, currentOperation];
                            if active_op.is_some() {
                                return;
                            }

                            let shared_info: Option<&AnyObject> =
                                msg_send![print_info_cls, sharedPrintInfo];
                            let Some(shared) = shared_info else {
                                return;
                            };
                            let copied_ptr: *mut AnyObject = msg_send![shared, copy];
                            let Some(print_info) = Retained::from_raw(copied_ptr) else {
                                return;
                            };

                            // 1 = NSPaperOrientationLandscape, 0 = NSPaperOrientationPortrait
                            let orientation: isize = if landscape { 1 } else { 0 };
                            let _: () = msg_send![&*print_info, setOrientation: orientation];
                            let _: () = msg_send![&*print_info, setLeftMargin: margin_pts];
                            let _: () = msg_send![&*print_info, setRightMargin: margin_pts];
                            let _: () = msg_send![&*print_info, setTopMargin: margin_pts];
                            let _: () = msg_send![&*print_info, setBottomMargin: margin_pts];
                            // 1 = NSPrintingPaginationModeFit so full document width stays on 1 page
                            let _: () = msg_send![&*print_info, setHorizontalPagination: 1usize];
                            let _: () = msg_send![&*print_info, setVerticallyCentered: false];

                            let op: Option<&AnyObject> =
                                msg_send![webview, printOperationWithPrintInfo: &*print_info];
                            let Some(print_op) = op else {
                                return;
                            };

                            let bounds: CgRect = msg_send![webview, bounds];
                            let op_view: Option<&AnyObject> = msg_send![print_op, view];
                            if let Some(view) = op_view {
                                let _: () = msg_send![view, setFrame: bounds];
                            }
                            let _: () = msg_send![print_op, setCanSpawnSeparateThread: true];

                            let nil_delegate: *mut AnyObject = std::ptr::null_mut();
                            let nil_sel: Option<Sel> = None;
                            let nil_ctx: *mut c_void = std::ptr::null_mut();
                            let _: () = msg_send![
                                print_op,
                                runOperationModalForWindow: ns_window,
                                delegate: nil_delegate,
                                didRunSelector: nil_sel,
                                contextInfo: nil_ctx
                            ];
                        }
                    }));
                });
            })
            .map_err(|e| e.to_string());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _guard = print_guard;
        let _ = (margin_pts, landscape);
        window.print().map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn print_report(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    title: Option<String>,
) -> Result<(), String> {
    require_authenticated(&state)?;
    run_print_with_margins(window, title, 0.0f64, true)
}

#[tauri::command]
pub fn render_tax_report_svg(
    state: State<'_, AppState>,
    unit: String,
    month: String,
    include_signatures: bool,
) -> Result<String, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let report = generate_tax_recap(&conn, &unit, &month)?;
    drop(conn);
    Ok(crate::tax_report::render_tax_report_svg(
        &report,
        include_signatures,
    ))
}

#[tauri::command]
pub fn export_tax_report_pdf(
    state: State<'_, AppState>,
    unit: String,
    month: String,
    include_signatures: bool,
) -> Result<String, String> {
    require_authenticated(&state)?;
    let report = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        generate_tax_recap(&conn, &unit, &month)?
    };
    let doc_part = sanitize_filename_segment(
        report
            .document_number
            .strip_prefix("No:")
            .unwrap_or(&report.document_number)
            .trim(),
    );
    let default_name = format!("{}.pdf", doc_part);

    let dialog = rfd::FileDialog::new()
        .add_filter("PDF Document (*.pdf)", &["pdf"])
        .set_file_name(&default_name)
        .save_file();

    let Some(target_path) = dialog else {
        return Ok("Ekspor dibatalkan oleh pengguna.".to_string());
    };

    crate::tax_report::export_tax_report_pdf(&report, include_signatures, &target_path)?;
    Ok(format!(
        "Laporan PDF berhasil disimpan ke: {}",
        target_path.display()
    ))
}

#[tauri::command]
pub fn export_tourism_report_pdf(
    state: State<'_, AppState>,
    unit: String,
    month: String,
    room_capacity: Option<i64>,
    accommodation_type: Option<String>,
) -> Result<String, String> {
    require_authenticated(&state)?;
    let (mut report, sign_name) = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        let rep = generate_tourism_report(&conn, &unit, &month, room_capacity.unwrap_or(14))?;
        let settings = db::get_settings(&conn).map_err(|e| e.to_string())?;
        let signer = settings
            .get("signName")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Pimpinan / Pengelola".to_string());
        (rep, signer)
    };

    if let Some(acc) = accommodation_type.as_deref().map(str::trim) {
        if matches!(acc, "Hotel Bintang" | "Hotel Non Bintang" | "Homestay") {
            report.accommodation_type = acc.to_string();
        }
    }

    let default_name = format!(
        "Form1_Wisatawan_{}_{}.pdf",
        sanitize_filename_segment(&report.unit),
        sanitize_filename_segment(&report.month)
    );

    let dialog = rfd::FileDialog::new()
        .add_filter("PDF Document (*.pdf)", &["pdf"])
        .set_file_name(&default_name)
        .save_file();

    let Some(target_path) = dialog else {
        return Ok("Ekspor dibatalkan oleh pengguna.".to_string());
    };

    crate::tax_report::export_tourism_report_pdf(&report, &sign_name, &target_path)?;
    Ok(format!(
        "Laporan Form 1 PDF berhasil disimpan ke: {}",
        target_path.display()
    ))
}

#[tauri::command]
pub fn print_certificate(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    title: Option<String>,
) -> Result<(), String> {
    require_authenticated(&state)?;
    run_print_with_margins(window, title, 0.0f64, true)
}

#[tauri::command]
pub fn set_window_title(window: tauri::WebviewWindow, title: String) -> Result<(), String> {
    window.set_title(&title).map_err(|e| e.to_string())
}
// ==========================================
// Unit Management Commands
// ==========================================

#[tauri::command]
pub fn get_units(state: State<'_, AppState>) -> Result<Vec<UnitRow>, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_units(&conn)
}

#[tauri::command]
pub fn add_unit(
    state: State<'_, AppState>,
    code: String,
    name: String,
    tax_rate: f64,
    address: Option<String>,
    npwpd: Option<String>,
) -> Result<i64, String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::add_unit(
        &conn,
        &code,
        &name,
        tax_rate,
        address.as_deref(),
        npwpd.as_deref(),
    )
}

#[tauri::command]
pub fn update_unit(
    state: State<'_, AppState>,
    id: i64,
    name: String,
    tax_rate: f64,
    address: Option<String>,
    npwpd: Option<String>,
    is_active: bool,
) -> Result<(), String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::update_unit(
        &conn,
        id,
        &name,
        tax_rate,
        address.as_deref(),
        npwpd.as_deref(),
        is_active,
    )
}

// ==========================================
// Settings Commands
// ==========================================

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<HashMap<String, String>, String> {
    let is_authenticated = state
        .current_user
        .lock()
        .map_err(|e| e.to_string())?
        .is_some();
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let full = db::get_settings(&conn)?;
    if is_authenticated {
        return Ok(full);
    }
    let mut public_only = HashMap::new();
    if let Some(biz_name) = full.get("businessName") {
        public_only.insert("businessName".to_string(), biz_name.clone());
    }
    Ok(public_only)
}

#[tauri::command]
pub fn update_settings(
    state: State<'_, AppState>,
    settings: HashMap<String, String>,
) -> Result<(), String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::update_settings(&conn, &settings)
}

// ==========================================
// Storage & Disaster Recovery (Backup/Restore)
// ==========================================

#[tauri::command]
pub fn get_storage_info(state: State<'_, AppState>) -> Result<StorageInfo, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_storage_info(&conn, &state.db_path, &state.archive_dir)
}

#[tauri::command]
pub fn backup_database_dialog(state: State<'_, AppState>) -> Result<String, String> {
    require_admin(&state)?;
    let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
    let default_name = format!("laporan_bapenda_backup_{}.sqlite", timestamp);

    let save_target = rfd::FileDialog::new()
        .add_filter("SQLite Database (*.sqlite, *.bak)", &["sqlite", "bak", "db"])
        .set_file_name(&default_name)
        .save_file();

    let target_path = match save_target {
        Some(p) => p,
        None => return Ok("Pencadangan dibatalkan oleh pengguna.".to_string()),
    };

    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::backup_database(&conn, &target_path)?;

    Ok(format!(
        "Database berhasil dicadangkan ke: {}",
        target_path.display()
    ))
}

pub fn restore_database_from_path_inner(
    state: &AppState,
    backup_file: &Path,
) -> Result<String, String> {
    require_admin_state(state)?;
    {
        let mut conn = state.db.lock().map_err(|e| e.to_string())?;
        db::restore_database(&state.db_path, backup_file)?;
        // Reopen SQLite connection via init_db so pre-v1.7/v1.7.0 backups run additive migrations
        let new_conn = db::init_db(&state.db_path)
            .map_err(|e| format!("Gagal memuat ulang koneksi database: {}", e))?;
        *conn = new_conn;
    }

    // Clear both local user session and cloud session without contacting the restored DB's URL
    {
        let mut current_user = state.current_user.lock().map_err(|e| e.to_string())?;
        *current_user = None;
    }
    clear_cloud_session(state);

    Ok("Database berhasil dipulihkan dari cadangan!".to_string())
}

#[tauri::command]
pub fn restore_database_dialog(state: State<'_, AppState>) -> Result<String, String> {
    require_admin(&state)?;
    let pick_target = rfd::FileDialog::new()
        .add_filter("SQLite Database (*.sqlite, *.bak)", &["sqlite", "bak", "db"])
        .pick_file();

    let backup_file = match pick_target {
        Some(p) => p,
        None => return Ok("Pemulihan dibatalkan oleh pengguna.".to_string()),
    };

    restore_database_from_path_inner(&state, &backup_file)
}

// ==========================================
// Training Certificates Commands
// ==========================================

fn build_render_data(
    state: &State<'_, AppState>,
    payload: &CertificatePreviewInput,
) -> Result<CertificateRenderData, String> {
    let settings = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::get_settings(&conn)?
    };
    Ok(CertificateRenderData::from_preview_input(
        payload,
        &state.cert_assets_dir,
        &settings,
    ))
}

#[tauri::command]
pub fn get_certificates(
    state: State<'_, AppState>,
    year: Option<String>,
    status: Option<String>,
    search: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
) -> Result<PaginatedCertificates, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_paginated_certificates(
        &conn,
        year.as_deref(),
        status.as_deref(),
        search.as_deref(),
        page.unwrap_or(1),
        page_size.unwrap_or(25),
    )
}

#[tauri::command]
pub fn get_certificate_years(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_certificate_years(&conn)
}

#[tauri::command]
pub fn get_next_certificate_no(
    state: State<'_, AppState>,
    year: Option<i32>,
    month: Option<u32>,
    department_code: Option<String>,
) -> Result<String, String> {
    require_authenticated(&state)?;
    let now = chrono::Local::now().date_naive();
    let target_year = year.unwrap_or_else(|| chrono::Datelike::year(&now));
    let target_month = month.unwrap_or_else(|| chrono::Datelike::month(&now));
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_next_certificate_number(&conn, target_year, target_month, department_code.as_deref())
}

#[tauri::command]
pub fn create_certificate(
    state: State<'_, AppState>,
    payload: TrainingCertificateInput,
) -> Result<TrainingCertificateRow, String> {
    let caller = require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::create_certificate(&conn, &payload, Some(&caller.username))
}

#[tauri::command]
pub fn update_certificate(
    state: State<'_, AppState>,
    id: i64,
    payload: TrainingCertificateInput,
) -> Result<TrainingCertificateRow, String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::update_certificate(&conn, id, &payload)
}

#[tauri::command]
pub fn set_certificate_status(
    state: State<'_, AppState>,
    id: i64,
    status: String,
) -> Result<TrainingCertificateRow, String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::set_certificate_status(&conn, id, &status)
}

#[tauri::command]
pub fn delete_certificate(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_certificate(&conn, id)
}

#[tauri::command]
pub fn preview_certificate_svg(
    state: State<'_, AppState>,
    payload: CertificatePreviewInput,
) -> Result<String, String> {
    require_authenticated(&state)?;
    let data = build_render_data(&state, &payload)?;
    Ok(certificate::render_certificate_svg(&data))
}

#[tauri::command]
pub fn export_certificate_pdf(
    state: State<'_, AppState>,
    payload: CertificatePreviewInput,
) -> Result<String, String> {
    require_authenticated(&state)?;
    let data = build_render_data(&state, &payload)?;
    let default_name = format!(
        "Certificate_{}_{}.pdf",
        sanitize_filename_segment(&data.certificate_no),
        sanitize_filename_segment(&data.recipient_name)
    );
    let dialog = rfd::FileDialog::new()
        .add_filter("PDF Document (*.pdf)", &["pdf"])
        .set_file_name(&default_name)
        .save_file();

    let Some(target_path) = dialog else {
        return Ok("Ekspor dibatalkan oleh pengguna.".to_string());
    };

    certificate::export_certificate_pdf(&data, &target_path)?;
    Ok(format!(
        "Sertifikat PDF berhasil disimpan ke: {}",
        target_path.display()
    ))
}

#[tauri::command]
pub fn export_certificate_png(
    state: State<'_, AppState>,
    payload: CertificatePreviewInput,
) -> Result<String, String> {
    require_authenticated(&state)?;
    let data = build_render_data(&state, &payload)?;
    let default_name = format!(
        "Certificate_{}_{}.png",
        sanitize_filename_segment(&data.certificate_no),
        sanitize_filename_segment(&data.recipient_name)
    );
    let dialog = rfd::FileDialog::new()
        .add_filter("PNG Image (*.png)", &["png"])
        .set_file_name(&default_name)
        .save_file();

    let Some(target_path) = dialog else {
        return Ok("Ekspor dibatalkan oleh pengguna.".to_string());
    };

    certificate::export_certificate_png(&data, &target_path)?;
    Ok(format!(
        "Sertifikat PNG (300 DPI) berhasil disimpan ke: {}",
        target_path.display()
    ))
}

#[tauri::command]
pub fn get_certificate_settings(
    state: State<'_, AppState>,
) -> Result<CertificateSettingsPayload, String> {
    require_authenticated(&state)?;
    let settings = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::get_settings(&conn)?
    };
    Ok(certificate::build_certificate_settings_payload(
        &state.cert_assets_dir,
        &settings,
    ))
}

#[tauri::command]
pub fn update_certificate_settings(
    state: State<'_, AppState>,
    signer_name: String,
    signer_title: String,
    program_name: String,
    paper_size: String,
    show_signature: bool,
    issued_city: Option<String>,
    body_template: Option<String>,
) -> Result<CertificateSettingsPayload, String> {
    require_admin(&state)?;
    let clean_signer = signer_name.trim();
    let clean_title = signer_title.trim();
    let clean_prog = program_name.trim();
    if clean_signer.is_empty() || clean_title.is_empty() || clean_prog.is_empty() {
        return Err("Nama penandatangan, jabatan, dan nama program tidak boleh kosong.".to_string());
    }
    let clean_paper = if paper_size.trim().eq_ignore_ascii_case("A4") {
        "A4"
    } else {
        "F4"
    };

    let mut updates = HashMap::new();
    updates.insert("certSignerName".to_string(), clean_signer.to_string());
    updates.insert("certSignerTitle".to_string(), clean_title.to_string());
    updates.insert("certProgramName".to_string(), clean_prog.to_string());
    updates.insert("certPaperSize".to_string(), clean_paper.to_string());
    updates.insert(
        "certShowSignature".to_string(),
        if show_signature { "1" } else { "0" }.to_string(),
    );
    if let Some(city) = issued_city {
        let trimmed = city.trim();
        let val = if trimmed.is_empty() {
            certificate::DEFAULT_ISSUED_CITY
        } else {
            trimmed
        };
        updates.insert("certIssuedCity".to_string(), val.to_string());
    }
    if let Some(tpl) = body_template {
        let trimmed = tpl.trim();
        let val = if trimmed.is_empty() {
            certificate::DEFAULT_BODY_TEMPLATE
        } else {
            trimmed
        };
        updates.insert("certBodyTemplate".to_string(), val.to_string());
    }

    let settings = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::update_settings(&conn, &updates)?;
        db::get_settings(&conn)?
    };
    Ok(certificate::build_certificate_settings_payload(
        &state.cert_assets_dir,
        &settings,
    ))
}

#[tauri::command]
pub fn upload_certificate_asset(
    state: State<'_, AppState>,
    kind: String,
) -> Result<Option<CertificateSettingsPayload>, String> {
    require_admin(&state)?;
    let clean_kind = kind.trim();
    let key_name = match clean_kind {
        "logo" => "certLogoFile",
        "signature" => "certSignatureFile",
        _ => return Err("Jenis aset sertifikat tidak valid.".to_string()),
    };

    let pick_target = rfd::FileDialog::new()
        .add_filter("Gambar PNG / JPEG (*.png, *.jpg, *.jpeg)", &["png", "jpg", "jpeg"])
        .pick_file();

    let Some(src_path) = pick_target else {
        return Ok(None);
    };

    let filename =
        certificate::validate_and_save_asset(&state.cert_assets_dir, clean_kind, &src_path)?;
    let mut updates = HashMap::new();
    updates.insert(key_name.to_string(), filename);
    if clean_kind == "signature" {
        updates.insert("certShowSignature".to_string(), "1".to_string());
    }

    let settings = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::update_settings(&conn, &updates)?;
        db::get_settings(&conn)?
    };
    Ok(Some(certificate::build_certificate_settings_payload(
        &state.cert_assets_dir,
        &settings,
    )))
}

#[tauri::command]
pub fn clear_certificate_asset(
    state: State<'_, AppState>,
    kind: String,
) -> Result<CertificateSettingsPayload, String> {
    require_admin(&state)?;
    let clean_kind = kind.trim();
    let key_name = match clean_kind {
        "logo" => "certLogoFile",
        "signature" => "certSignatureFile",
        _ => return Err("Jenis aset sertifikat tidak valid.".to_string()),
    };

    certificate::remove_custom_asset(&state.cert_assets_dir, clean_kind)?;

    let mut updates = HashMap::new();
    updates.insert(key_name.to_string(), String::new());
    if clean_kind == "signature" {
        updates.insert("certShowSignature".to_string(), "0".to_string());
    }

    let settings = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::update_settings(&conn, &updates)?;
        db::get_settings(&conn)?
    };
    Ok(certificate::build_certificate_settings_payload(
        &state.cert_assets_dir,
        &settings,
    ))
}

#[tauri::command]
pub fn get_departments(state: State<'_, AppState>) -> Result<Vec<DepartmentRow>, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_departments(&conn)
}

#[tauri::command]
pub fn save_department(
    state: State<'_, AppState>,
    payload: DepartmentInput,
) -> Result<DepartmentRow, String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::save_department(&conn, &payload)
}

#[tauri::command]
pub fn delete_department(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_department(&conn, id)
}

#[tauri::command]
pub fn get_program_types(state: State<'_, AppState>) -> Result<Vec<ProgramTypeRow>, String> {
    require_authenticated(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_program_types(&conn)
}

#[tauri::command]
pub fn save_program_type(
    state: State<'_, AppState>,
    payload: ProgramTypeInput,
) -> Result<ProgramTypeRow, String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::save_program_type(&conn, &payload)
}

#[tauri::command]
pub fn delete_program_type(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    require_admin(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_program_type(&conn, id)
}

// ==========================================
// Invoices & Cloud Sync Commands (FEAT-11)
// ==========================================

fn load_cloud_mode(state: &AppState) -> Result<(bool, String), String> {
    let settings = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::get_settings(&conn)?
    };
    Ok((
        is_cloud_enabled(&settings),
        cloud_url_from_settings(&settings),
    ))
}

fn run_cloud_authed_with_token<T, F>(
    state: &AppState,
    op: F,
) -> Result<(T, Option<String>), String>
where
    F: FnOnce(&InvoiceCloudClient) -> Result<T, String>,
{
    let (enabled, cloud_url) = load_cloud_mode(state)?;
    if !enabled {
        return Err("Mode Cloud Invoice sedang tidak aktif.".to_string());
    }
    if cloud_url.is_empty() {
        return Err("URL server Cloud belum dikonfigurasi.".to_string());
    }
    let token = state
        .cloud_session
        .lock()
        .map_err(|e| e.to_string())?
        .token
        .clone();
    if token.is_none() {
        return Err("Sesi Cloud belum masuk. Silakan login Cloud terlebih dahulu.".to_string());
    }
    let client = InvoiceCloudClient::new(cloud_url, token.clone())?;
    match op(&client) {
        Ok(val) => Ok((val, token)),
        Err(err) => {
            clear_cloud_session_if_unauthorized(state, &client);
            Err(err)
        }
    }
}

fn run_cloud_authed<T, F>(state: &AppState, op: F) -> Result<T, String>
where
    F: FnOnce(&InvoiceCloudClient) -> Result<T, String>,
{
    run_cloud_authed_with_token(state, op).map(|(val, _)| val)
}

fn cache_cloud_settings_if_token_matches(
    state: &AppState,
    expected_token: Option<&str>,
    settings: &CloudSettingsResponse,
) {
    let Some(tok) = expected_token else {
        return;
    };
    if let Ok(mut guard) = state.cloud_session.lock() {
        if guard.token.as_deref() == Some(tok) {
            guard.cached_settings = Some(settings.clone());
        }
    }
}

fn fetch_and_cache_cloud_settings(state: &AppState) -> Result<CloudSettingsResponse, String> {
    let (settings, used_token) = run_cloud_authed_with_token(state, |client| client.get_settings())?;
    cache_cloud_settings_if_token_matches(state, used_token.as_deref(), &settings);
    Ok(settings)
}

fn ensure_cloud_settings(state: &AppState) -> Result<CloudSettingsResponse, String> {
    {
        let guard = state.cloud_session.lock().map_err(|e| e.to_string())?;
        if guard.token.is_some() {
            if let Some(cached) = &guard.cached_settings {
                return Ok(cached.clone());
            }
        }
    }
    fetch_and_cache_cloud_settings(state)
}

fn cloud_settings_to_invoice_payload(cfg: &CloudSettingsResponse) -> InvoiceSettingsPayload {
    let mut payload = cfg.into_invoice_settings_payload();
    if payload.logo_data_uri.trim().is_empty() {
        payload.logo_data_uri = invoice::default_logo_data_uri();
    }
    payload
}

fn validate_asset_kind(kind: &str) -> Result<&'static str, String> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "logo" => Ok("logo"),
        "signature" => Ok("signature"),
        _ => Err("Jenis aset harus 'logo' atau 'signature'.".to_string()),
    }
}

fn build_invoice_render_data_inner(
    state: &AppState,
    payload: &InvoicePreviewInput,
) -> Result<InvoiceRenderData, String> {
    let settings = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::get_settings(&conn)?
    };
    if is_cloud_enabled(&settings) {
        let cloud_settings = ensure_cloud_settings(state)?;
        Ok(build_render_data_with_cloud(payload, &cloud_settings))
    } else {
        Ok(InvoiceRenderData::from_preview_input(
            payload,
            &state.cert_assets_dir,
            &settings,
        ))
    }
}

pub fn get_invoices_inner(
    state: &AppState,
    invoice_type: Option<&str>,
    status: Option<&str>,
    year: Option<&str>,
    search: Option<&str>,
    page: Option<usize>,
    page_size: Option<usize>,
) -> Result<PaginatedInvoices, String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    let page_num = page.unwrap_or(1);
    let page_sz = page_size.unwrap_or(25);
    if cloud_enabled {
        return run_cloud_authed(state, |client| {
            client.get_invoices(invoice_type, status, year, search, page_num, page_sz)
        });
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_paginated_invoices(&conn, invoice_type, status, year, search, page_num, page_sz)
}

pub fn get_invoice_detail_inner(state: &AppState, id: i64) -> Result<InvoiceRow, String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.get_invoice_detail(id));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_invoice_by_id(&conn, id)
}

pub fn get_invoice_years_inner(state: &AppState) -> Result<Vec<String>, String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.get_invoice_years());
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_invoice_years(&conn)
}

pub fn get_next_invoice_no_inner(
    state: &AppState,
    invoice_type: &str,
    year: Option<i32>,
    month: Option<u32>,
) -> Result<String, String> {
    require_authenticated_state(state)?;
    let now = chrono::Local::now().date_naive();
    let target_year = year.unwrap_or_else(|| chrono::Datelike::year(&now));
    let target_month = month.unwrap_or_else(|| chrono::Datelike::month(&now));
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| {
            client.get_next_invoice_no(invoice_type, target_year, target_month)
        });
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_next_invoice_number(&conn, invoice_type, target_year, target_month)
}

pub fn create_invoice_inner(
    state: &AppState,
    payload: &InvoiceInput,
) -> Result<InvoiceRow, String> {
    let caller = require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.create_invoice(payload));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::create_invoice(&conn, payload, Some(&caller.username))
}

pub fn update_invoice_inner(
    state: &AppState,
    id: i64,
    payload: &InvoiceInput,
) -> Result<InvoiceRow, String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.update_invoice(id, payload));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::update_invoice(&conn, id, payload)
}

pub fn set_invoice_status_inner(
    state: &AppState,
    id: i64,
    status: &str,
) -> Result<InvoiceRow, String> {
    require_admin_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.set_invoice_status(id, status));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::set_invoice_status(&conn, id, status)
}

pub fn delete_invoice_inner(state: &AppState, id: i64) -> Result<(), String> {
    require_admin_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.delete_invoice(id));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_invoice(&conn, id)
}

pub fn preview_invoice_svg_inner(
    state: &AppState,
    payload: &InvoicePreviewInput,
) -> Result<String, String> {
    require_authenticated_state(state)?;
    let data = build_invoice_render_data_inner(state, payload)?;
    Ok(invoice::render_invoice_svg(&data))
}

pub fn get_invoice_settings_inner(state: &AppState) -> Result<InvoiceSettingsPayload, String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        let cfg = fetch_and_cache_cloud_settings(state)?;
        return Ok(cloud_settings_to_invoice_payload(&cfg));
    }
    let settings = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::get_settings(&conn)?
    };
    Ok(invoice::build_invoice_settings_payload(
        &state.cert_assets_dir,
        &settings,
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn update_invoice_settings_inner(
    state: &AppState,
    bank_name: &str,
    bank_account_name: &str,
    bank_account_number: &str,
    payment_note: &str,
    default_tax_rate: f64,
    issued_city: &str,
    signer_name: &str,
    signer_title: &str,
    signature_mode: &str,
) -> Result<InvoiceSettingsPayload, String> {
    require_admin_state(state)?;
    let clean_bank = bank_name.trim();
    let clean_an = bank_account_name.trim();
    let clean_rek = bank_account_number.trim();
    let clean_signer = signer_name.trim();
    let clean_title = signer_title.trim();
    if clean_bank.is_empty() || clean_an.is_empty() || clean_rek.is_empty() {
        return Err("Nama bank, A/N, dan nomor rekening tidak boleh kosong.".to_string());
    }
    if clean_signer.is_empty() || clean_title.is_empty() {
        return Err("Nama penandatangan dan jabatan tidak boleh kosong.".to_string());
    }
    if !default_tax_rate.is_finite() || !(0.0..=100.0).contains(&default_tax_rate) {
        return Err("Tarif pajak bawaan harus antara 0% dan 100%.".to_string());
    }
    let clean_mode = invoice::normalize_signature_mode(
        Some(signature_mode),
        invoice::DEFAULT_SIGNATURE_MODE,
    )?;

    let clean_note = if payment_note.trim().is_empty() {
        invoice::DEFAULT_PAYMENT_NOTE.to_string()
    } else {
        payment_note.trim().to_string()
    };
    let clean_city = if issued_city.trim().is_empty() {
        invoice::DEFAULT_ISSUED_CITY.to_string()
    } else {
        issued_city.trim().to_string()
    };

    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        let existing = ensure_cloud_settings(state)?;
        let input = UpdateInvoiceSettingsInput {
            business_name: existing.business_name,
            business_address: existing.business_address,
            contact_number: existing.contact_number,
            bank_name: clean_bank.to_string(),
            bank_account_name: clean_an.to_string(),
            bank_account_number: clean_rek.to_string(),
            payment_note: clean_note,
            default_tax_rate,
            issued_city: clean_city,
            signer_name: clean_signer.to_string(),
            signer_title: clean_title.to_string(),
            signature_mode: clean_mode,
        };
        let updated = update_invoice_cloud_settings_inner(state, &input)?;
        return Ok(cloud_settings_to_invoice_payload(&updated));
    }

    let mut updates = HashMap::new();
    updates.insert("invBankName".to_string(), clean_bank.to_string());
    updates.insert("invBankAccountName".to_string(), clean_an.to_string());
    updates.insert("invBankAccountNumber".to_string(), clean_rek.to_string());
    updates.insert("invPaymentNote".to_string(), clean_note);
    updates.insert(
        "invDefaultTaxRate".to_string(),
        format!("{}", default_tax_rate),
    );
    updates.insert("invIssuedCity".to_string(), clean_city);
    updates.insert("invSignerName".to_string(), clean_signer.to_string());
    updates.insert("invSignerTitle".to_string(), clean_title.to_string());
    updates.insert("invSignatureMode".to_string(), clean_mode);

    let settings = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::update_settings(&conn, &updates)?;
        let _ =
            db::upsert_default_invoice_bank_from_settings(&conn, clean_bank, clean_an, clean_rek);
        db::get_settings(&conn)?
    };
    Ok(invoice::build_invoice_settings_payload(
        &state.cert_assets_dir,
        &settings,
    ))
}

pub fn get_invoice_holds_inner(state: &AppState) -> Result<Vec<InvoiceHoldRow>, String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.get_holds());
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_invoice_holds(&conn)
}

pub fn save_invoice_hold_inner(
    state: &AppState,
    payload: &InvoiceHoldInput,
) -> Result<InvoiceHoldRow, String> {
    let caller = require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.save_hold(payload));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::save_invoice_hold(&conn, payload, Some(&caller.username))
}

pub fn delete_invoice_hold_inner(state: &AppState, id: i64) -> Result<(), String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.delete_hold(id));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_invoice_hold(&conn, id)
}

pub fn get_invoice_catalog_items_inner(
    state: &AppState,
    item_type: Option<&str>,
) -> Result<Vec<InvoiceCatalogItemRow>, String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.get_catalog(item_type));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_invoice_catalog_items(&conn, item_type)
}

pub fn save_invoice_catalog_item_inner(
    state: &AppState,
    payload: &InvoiceCatalogItemInput,
) -> Result<InvoiceCatalogItemRow, String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.save_catalog_item(payload));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::save_invoice_catalog_item(&conn, payload)
}

pub fn delete_invoice_catalog_item_inner(state: &AppState, id: i64) -> Result<(), String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.delete_catalog_item(id));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_invoice_catalog_item(&conn, id)
}

pub fn get_invoice_bank_accounts_inner(
    state: &AppState,
) -> Result<Vec<InvoiceBankAccountRow>, String> {
    require_authenticated_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.get_banks());
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_invoice_bank_accounts(&conn)
}

pub fn save_invoice_bank_account_inner(
    state: &AppState,
    payload: &InvoiceBankAccountInput,
) -> Result<InvoiceBankAccountRow, String> {
    require_admin_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.save_bank(payload));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::save_invoice_bank_account(&conn, payload)
}

pub fn delete_invoice_bank_account_inner(state: &AppState, id: i64) -> Result<(), String> {
    require_admin_state(state)?;
    let (cloud_enabled, _) = load_cloud_mode(state)?;
    if cloud_enabled {
        return run_cloud_authed(state, |client| client.delete_bank(id));
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::delete_invoice_bank_account(&conn, id)
}

// ==========================================
// Invoice Cloud Sync, Migration, Settings & Users Helpers
// ==========================================

pub fn get_invoice_cloud_status_inner(state: &AppState) -> Result<InvoiceCloudStatus, String> {
    let (cloud_enabled, cloud_url) = load_cloud_mode(state)?;
    let sess = state.cloud_session.lock().map_err(|e| e.to_string())?;
    let cloud_connected = sess
        .token
        .as_ref()
        .is_some_and(|t| !t.trim().is_empty())
        && sess.user.is_some();
    let cloud_user = if cloud_connected {
        sess.user.clone()
    } else {
        None
    };
    Ok(InvoiceCloudStatus {
        cloud_enabled,
        cloud_url,
        cloud_connected,
        cloud_user,
    })
}

pub fn configure_invoice_cloud_inner(
    state: &AppState,
    cloud_enabled: bool,
    cloud_url: &str,
) -> Result<InvoiceCloudStatus, String> {
    require_admin_state(state)?;
    let clean_url = if cloud_enabled || !cloud_url.trim().is_empty() {
        InvoiceCloudClient::new(cloud_url, None)?
            .base_url()
            .to_string()
    } else {
        String::new()
    };

    let prev_url = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        let current = db::get_settings(&conn)?;
        let prev_url = cloud_url_from_settings(&current);
        let mut updates = HashMap::new();
        updates.insert(
            "invCloudEnabled".to_string(),
            if cloud_enabled { "1" } else { "0" }.to_string(),
        );
        updates.insert("invCloudUrl".to_string(), clean_url.clone());
        db::update_settings(&conn, &updates)?;
        prev_url
    };

    if !cloud_enabled || prev_url != clean_url {
        clear_cloud_session(state);
    }

    get_invoice_cloud_status_inner(state)
}

pub fn test_invoice_cloud_connection_inner(
    state: &AppState,
    cloud_url: &str,
) -> Result<CloudHealthResponse, String> {
    require_admin_state(state)?;
    let client = InvoiceCloudClient::new(cloud_url, None)?;
    client.health()
}

pub fn invoice_cloud_login_inner(
    state: &AppState,
    username: &str,
    pin: &str,
) -> Result<InvoiceCloudStatus, String> {
    require_authenticated_state(state)?;
    let clean_user = username.trim();
    if clean_user.is_empty() || pin.is_empty() {
        return Err("Username dan PIN Cloud wajib diisi.".to_string());
    }
    let (_, cloud_url) = load_cloud_mode(state)?;
    if cloud_url.is_empty() {
        return Err("URL server Cloud belum dikonfigurasi.".to_string());
    }
    let mut client = InvoiceCloudClient::new(cloud_url, None)?;
    let resp = match client.login(clean_user, pin) {
        Ok(r) => r,
        Err(err) => {
            clear_cloud_session_if_unauthorized(state, &client);
            return Err(err);
        }
    };
    {
        let mut guard = state.cloud_session.lock().map_err(|e| e.to_string())?;
        guard.token = Some(resp.token);
        guard.user = Some(resp.user);
        guard.cached_settings = None;
    }
    get_invoice_cloud_status_inner(state)
}

pub fn invoice_cloud_logout_inner(state: &AppState) -> Result<InvoiceCloudStatus, String> {
    require_authenticated_state(state)?;
    revoke_cloud_session_best_effort(state);
    clear_cloud_session(state);
    get_invoice_cloud_status_inner(state)
}

pub fn get_local_invoice_migration_summary_inner(
    state: &AppState,
) -> Result<LocalMigrationSummary, String> {
    require_admin_state(state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    build_local_migration_summary(&conn, &state.cert_assets_dir)
}

pub fn migrate_local_invoices_to_cloud_inner(
    state: &AppState,
    cloud_url: &str,
    username: &str,
    pin: &str,
    overwrite_settings: bool,
    overwrite_assets: bool,
) -> Result<MigrationReport, String> {
    require_admin_state(state)?;
    let mut client = InvoiceCloudClient::new(cloud_url, None)?;
    let clean_user = username.trim();

    let fresh_login = if !clean_user.is_empty() && !pin.is_empty() {
        match client.login(clean_user, pin) {
            Ok(r) => Some(r),
            Err(err) => {
                clear_cloud_session_if_unauthorized(state, &client);
                return Err(err);
            }
        }
    } else {
        let existing_token = state
            .cloud_session
            .lock()
            .map_err(|e| e.to_string())?
            .token
            .clone();
        match existing_token {
            Some(tok) => {
                client.set_token(Some(tok));
                None
            }
            None => {
                return Err("Username dan PIN Cloud wajib diisi untuk migrasi.".to_string());
            }
        }
    };

    let (payload, local_warnings) = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        build_local_migration_payload(
            &conn,
            &state.cert_assets_dir,
            overwrite_settings,
            overwrite_assets,
        )?
    };

    let mut report = match client.import_migration(&payload) {
        Ok(r) => r,
        Err(err) => {
            clear_cloud_session_if_unauthorized(state, &client);
            return Err(err);
        }
    };

    if !local_warnings.is_empty() {
        let mut combined = local_warnings;
        combined.extend(report.warnings);
        report.warnings = combined;
    }

    if let Some(resp) = fresh_login {
        let mut guard = state.cloud_session.lock().map_err(|e| e.to_string())?;
        guard.token = Some(resp.token);
        guard.user = Some(resp.user);
        guard.cached_settings = None;
    }

    Ok(report)
}

pub fn get_invoice_cloud_settings_inner(
    state: &AppState,
) -> Result<CloudSettingsResponse, String> {
    require_authenticated_state(state)?;
    fetch_and_cache_cloud_settings(state)
}

pub fn update_invoice_cloud_settings_inner(
    state: &AppState,
    payload: &UpdateInvoiceSettingsInput,
) -> Result<CloudSettingsResponse, String> {
    require_admin_state(state)?;
    let clean_business = payload.business_name.trim();
    if clean_business.is_empty() {
        return Err("Nama usaha Cloud tidak boleh kosong.".to_string());
    }
    let clean_bank = payload.bank_name.trim();
    let clean_an = payload.bank_account_name.trim();
    let clean_rek = payload.bank_account_number.trim();
    let clean_signer = payload.signer_name.trim();
    let clean_title = payload.signer_title.trim();
    if clean_bank.is_empty() || clean_an.is_empty() || clean_rek.is_empty() {
        return Err("Nama bank, A/N, dan nomor rekening tidak boleh kosong.".to_string());
    }
    if clean_signer.is_empty() || clean_title.is_empty() {
        return Err("Nama penandatangan dan jabatan tidak boleh kosong.".to_string());
    }
    if !payload.default_tax_rate.is_finite() || !(0.0..=100.0).contains(&payload.default_tax_rate) {
        return Err("Tarif pajak bawaan harus antara 0% dan 100%.".to_string());
    }
    let clean_mode = invoice::normalize_signature_mode(
        Some(&payload.signature_mode),
        invoice::DEFAULT_SIGNATURE_MODE,
    )?;
    let normalized = UpdateInvoiceSettingsInput {
        business_name: clean_business.to_string(),
        business_address: payload.business_address.trim().to_string(),
        contact_number: payload.contact_number.trim().to_string(),
        bank_name: clean_bank.to_string(),
        bank_account_name: clean_an.to_string(),
        bank_account_number: clean_rek.to_string(),
        payment_note: if payload.payment_note.trim().is_empty() {
            invoice::DEFAULT_PAYMENT_NOTE.to_string()
        } else {
            payload.payment_note.trim().to_string()
        },
        default_tax_rate: payload.default_tax_rate,
        issued_city: if payload.issued_city.trim().is_empty() {
            invoice::DEFAULT_ISSUED_CITY.to_string()
        } else {
            payload.issued_city.trim().to_string()
        },
        signer_name: clean_signer.to_string(),
        signer_title: clean_title.to_string(),
        signature_mode: clean_mode,
    };

    let (updated, used_token) =
        run_cloud_authed_with_token(state, |client| client.update_settings(&normalized))?;
    cache_cloud_settings_if_token_matches(state, used_token.as_deref(), &updated);
    Ok(updated)
}

pub fn upload_invoice_cloud_asset_file_inner(
    state: &AppState,
    kind: &str,
    path: &Path,
) -> Result<CloudSettingsResponse, String> {
    require_admin_state(state)?;
    let clean_kind = validate_asset_kind(kind)?;
    let (mime_type, data_b64) = validate_cloud_image_file(path)?;
    let (updated, used_token) = run_cloud_authed_with_token(state, |client| {
        client.upload_asset(clean_kind, mime_type, &data_b64)
    })?;
    cache_cloud_settings_if_token_matches(state, used_token.as_deref(), &updated);
    Ok(updated)
}

pub fn clear_invoice_cloud_asset_inner(
    state: &AppState,
    kind: &str,
) -> Result<CloudSettingsResponse, String> {
    require_admin_state(state)?;
    let clean_kind = validate_asset_kind(kind)?;
    let (updated, used_token) =
        run_cloud_authed_with_token(state, |client| client.delete_asset(clean_kind))?;
    cache_cloud_settings_if_token_matches(state, used_token.as_deref(), &updated);
    Ok(updated)
}

pub fn invoice_cloud_list_users_inner(state: &AppState) -> Result<Vec<CloudUserProfile>, String> {
    require_admin_state(state)?;
    run_cloud_authed(state, |client| client.list_users())
}

pub fn invoice_cloud_create_user_inner(
    state: &AppState,
    payload: &CreateUserInput,
) -> Result<CloudUserProfile, String> {
    require_admin_state(state)?;
    run_cloud_authed(state, |client| client.create_user(payload))
}

pub fn invoice_cloud_delete_user_inner(state: &AppState, id: i64) -> Result<(), String> {
    require_admin_state(state)?;
    run_cloud_authed(state, |client| client.delete_user(id))
}

pub fn invoice_cloud_change_pin_inner(
    state: &AppState,
    target_user_id: Option<i64>,
    current_pin: Option<&str>,
    new_pin: &str,
) -> Result<(), String> {
    require_authenticated_state(state)?;
    let (active_cloud_user, pre_token, cloud_url) = {
        let (_, url) = load_cloud_mode(state)?;
        let guard = state.cloud_session.lock().map_err(|e| e.to_string())?;
        (guard.user.clone(), guard.token.clone(), url)
    };

    let ((), used_token) = run_cloud_authed_with_token(state, |client| {
        client.change_pin(target_user_id, current_pin, new_pin)
    })?;

    let is_self_change = match (target_user_id, active_cloud_user.as_ref()) {
        (None, Some(_)) => true,
        (Some(tid), Some(u)) => tid == u.id,
        _ => false,
    };

    if is_self_change {
        if let Some(u) = active_cloud_user {
            let expected_tok = used_token.or(pre_token);
            let reauth = InvoiceCloudClient::new(cloud_url, None)
                .and_then(|mut c| c.login(&u.username, new_pin));
            let mut guard = state.cloud_session.lock().map_err(|e| e.to_string())?;
            if guard.token.as_deref() == expected_tok.as_deref() {
                match reauth {
                    Ok(login_resp) => {
                        guard.token = Some(login_resp.token);
                        guard.user = Some(login_resp.user);
                    }
                    Err(_) => {
                        *guard = CloudSessionState::default();
                    }
                }
            }
        }
    }

    Ok(())
}

// ==========================================
// Tauri IPC Wrappers (Invoices + Cloud)
// ==========================================

#[tauri::command]
pub fn get_invoices(
    state: State<'_, AppState>,
    invoice_type: Option<String>,
    status: Option<String>,
    year: Option<String>,
    search: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
) -> Result<PaginatedInvoices, String> {
    get_invoices_inner(
        &state,
        invoice_type.as_deref(),
        status.as_deref(),
        year.as_deref(),
        search.as_deref(),
        page,
        page_size,
    )
}

#[tauri::command]
pub fn get_invoice_detail(state: State<'_, AppState>, id: i64) -> Result<InvoiceRow, String> {
    get_invoice_detail_inner(&state, id)
}

#[tauri::command]
pub fn get_invoice_years(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    get_invoice_years_inner(&state)
}

#[tauri::command]
pub fn get_next_invoice_no(
    state: State<'_, AppState>,
    invoice_type: String,
    year: Option<i32>,
    month: Option<u32>,
) -> Result<String, String> {
    get_next_invoice_no_inner(&state, &invoice_type, year, month)
}

#[tauri::command]
pub fn create_invoice(
    state: State<'_, AppState>,
    payload: InvoiceInput,
) -> Result<InvoiceRow, String> {
    create_invoice_inner(&state, &payload)
}

#[tauri::command]
pub fn update_invoice(
    state: State<'_, AppState>,
    id: i64,
    payload: InvoiceInput,
) -> Result<InvoiceRow, String> {
    update_invoice_inner(&state, id, &payload)
}

#[tauri::command]
pub fn set_invoice_status(
    state: State<'_, AppState>,
    id: i64,
    status: String,
) -> Result<InvoiceRow, String> {
    set_invoice_status_inner(&state, id, &status)
}

#[tauri::command]
pub fn delete_invoice(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    delete_invoice_inner(&state, id)
}

#[tauri::command]
pub fn preview_invoice_svg(
    state: State<'_, AppState>,
    payload: InvoicePreviewInput,
) -> Result<String, String> {
    preview_invoice_svg_inner(&state, &payload)
}

#[tauri::command]
pub fn export_invoice_pdf(
    state: State<'_, AppState>,
    payload: InvoicePreviewInput,
) -> Result<String, String> {
    require_authenticated(&state)?;
    let data = build_invoice_render_data_inner(&state, &payload)?;
    let default_name = format!(
        "Invoice_{}_{}.pdf",
        sanitize_filename_segment(&data.invoice_no),
        sanitize_filename_segment(&data.bill_to)
    );
    let dialog = rfd::FileDialog::new()
        .add_filter("PDF Document (*.pdf)", &["pdf"])
        .set_file_name(&default_name)
        .save_file();

    let Some(target_path) = dialog else {
        return Ok("Ekspor dibatalkan oleh pengguna.".to_string());
    };

    invoice::export_invoice_pdf(&data, &target_path)?;
    Ok(format!(
        "Invoice PDF berhasil disimpan ke: {}",
        target_path.display()
    ))
}

#[tauri::command]
pub fn print_invoice(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    title: Option<String>,
) -> Result<(), String> {
    require_authenticated(&state)?;
    run_print_with_margins(window, title, 0.0f64, false)
}

#[tauri::command]
pub fn get_invoice_settings(state: State<'_, AppState>) -> Result<InvoiceSettingsPayload, String> {
    get_invoice_settings_inner(&state)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn update_invoice_settings(
    state: State<'_, AppState>,
    bank_name: String,
    bank_account_name: String,
    bank_account_number: String,
    payment_note: String,
    default_tax_rate: f64,
    issued_city: String,
    signer_name: String,
    signer_title: String,
    signature_mode: String,
) -> Result<InvoiceSettingsPayload, String> {
    update_invoice_settings_inner(
        &state,
        &bank_name,
        &bank_account_name,
        &bank_account_number,
        &payment_note,
        default_tax_rate,
        &issued_city,
        &signer_name,
        &signer_title,
        &signature_mode,
    )
}

#[tauri::command]
pub fn get_invoice_holds(state: State<'_, AppState>) -> Result<Vec<InvoiceHoldRow>, String> {
    get_invoice_holds_inner(&state)
}

#[tauri::command]
pub fn save_invoice_hold(
    state: State<'_, AppState>,
    payload: InvoiceHoldInput,
) -> Result<InvoiceHoldRow, String> {
    save_invoice_hold_inner(&state, &payload)
}

#[tauri::command]
pub fn delete_invoice_hold(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    delete_invoice_hold_inner(&state, id)
}

#[tauri::command]
pub fn get_invoice_catalog_items(
    state: State<'_, AppState>,
    item_type: Option<String>,
) -> Result<Vec<InvoiceCatalogItemRow>, String> {
    get_invoice_catalog_items_inner(&state, item_type.as_deref())
}

#[tauri::command]
pub fn save_invoice_catalog_item(
    state: State<'_, AppState>,
    payload: InvoiceCatalogItemInput,
) -> Result<InvoiceCatalogItemRow, String> {
    save_invoice_catalog_item_inner(&state, &payload)
}

#[tauri::command]
pub fn delete_invoice_catalog_item(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    delete_invoice_catalog_item_inner(&state, id)
}

#[tauri::command]
pub fn get_invoice_bank_accounts(
    state: State<'_, AppState>,
) -> Result<Vec<InvoiceBankAccountRow>, String> {
    get_invoice_bank_accounts_inner(&state)
}

#[tauri::command]
pub fn save_invoice_bank_account(
    state: State<'_, AppState>,
    payload: InvoiceBankAccountInput,
) -> Result<InvoiceBankAccountRow, String> {
    save_invoice_bank_account_inner(&state, &payload)
}

#[tauri::command]
pub fn delete_invoice_bank_account(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    delete_invoice_bank_account_inner(&state, id)
}

#[tauri::command]
pub fn get_invoice_cloud_status(
    state: State<'_, AppState>,
) -> Result<InvoiceCloudStatus, String> {
    get_invoice_cloud_status_inner(&state)
}

#[tauri::command]
pub fn configure_invoice_cloud(
    state: State<'_, AppState>,
    cloud_enabled: bool,
    cloud_url: String,
) -> Result<InvoiceCloudStatus, String> {
    configure_invoice_cloud_inner(&state, cloud_enabled, &cloud_url)
}

#[tauri::command]
pub fn test_invoice_cloud_connection(
    state: State<'_, AppState>,
    cloud_url: String,
) -> Result<CloudHealthResponse, String> {
    test_invoice_cloud_connection_inner(&state, &cloud_url)
}

#[tauri::command]
pub fn invoice_cloud_login(
    state: State<'_, AppState>,
    username: String,
    pin: String,
) -> Result<InvoiceCloudStatus, String> {
    invoice_cloud_login_inner(&state, &username, &pin)
}

#[tauri::command]
pub fn invoice_cloud_logout(state: State<'_, AppState>) -> Result<InvoiceCloudStatus, String> {
    invoice_cloud_logout_inner(&state)
}

#[tauri::command]
pub fn get_local_invoice_migration_summary(
    state: State<'_, AppState>,
) -> Result<LocalMigrationSummary, String> {
    get_local_invoice_migration_summary_inner(&state)
}

#[tauri::command]
pub fn migrate_local_invoices_to_cloud(
    state: State<'_, AppState>,
    cloud_url: String,
    username: String,
    pin: String,
    overwrite_settings: bool,
    overwrite_assets: bool,
) -> Result<MigrationReport, String> {
    migrate_local_invoices_to_cloud_inner(
        &state,
        &cloud_url,
        &username,
        &pin,
        overwrite_settings,
        overwrite_assets,
    )
}

const MAX_CLOUD_BACKUP_FILE_BYTES: u64 = 10 * 1024 * 1024;

pub fn backup_invoice_cloud_to_path_inner(
    state: &AppState,
    target_path: &Path,
) -> Result<CloudBackupCounts, String> {
    require_admin_state(state)?;
    let snapshot = run_cloud_authed(state, |client| client.export_cloud_backup())?;
    if snapshot.format != CLOUD_BACKUP_FORMAT || snapshot.version != CLOUD_BACKUP_VERSION {
        return Err(
            "Format atau versi cadangan Database Cloud dari server tidak dikenali.".to_string(),
        );
    }
    let json = serde_json::to_string_pretty(&snapshot)
        .map_err(|e| format!("Gagal memformat JSON cadangan Cloud: {}", e))?;
    std::fs::write(target_path, json)
        .map_err(|e| format!("Gagal menyimpan berkas cadangan Cloud: {}", e))?;
    Ok(snapshot.counts)
}

pub fn restore_invoice_cloud_from_path_inner(
    state: &AppState,
    backup_path: &Path,
    overwrite_settings: bool,
    overwrite_assets: bool,
) -> Result<MigrationReport, String> {
    require_admin_state(state)?;
    let meta = std::fs::metadata(backup_path)
        .map_err(|e| format!("Gagal membaca metadata berkas cadangan: {}", e))?;
    if !meta.is_file() {
        return Err("Jalur yang dipilih bukan berkas yang valid.".to_string());
    }
    if meta.len() == 0 {
        return Err("Berkas cadangan Cloud kosong.".to_string());
    }
    if meta.len() > MAX_CLOUD_BACKUP_FILE_BYTES {
        return Err(
            "Ukuran berkas cadangan Cloud melebihi batas maksimum 10 MB.".to_string(),
        );
    }
    let raw = std::fs::read_to_string(backup_path)
        .map_err(|e| format!("Gagal membaca berkas cadangan Cloud: {}", e))?;
    let snapshot: CloudBackupSnapshot = serde_json::from_str(&raw)
        .map_err(|e| format!("Format JSON berkas cadangan Cloud tidak valid: {}", e))?;
    if snapshot.format != CLOUD_BACKUP_FORMAT || snapshot.version != CLOUD_BACKUP_VERSION {
        return Err(
            "Berkas yang dipilih bukan cadangan Database Cloud Anda Invoice yang valid (format/versi tidak cocok)."
                .to_string(),
        );
    }

    let mut payload = snapshot.data;
    // Never allow backup files to create or overwrite Cloud user credentials
    payload.users.clear();
    payload.overwrite_settings = overwrite_settings;
    payload.overwrite_assets = overwrite_assets;

    let report = run_cloud_authed(state, |client| client.import_migration(&payload))?;
    if let Ok(mut guard) = state.cloud_session.lock() {
        guard.cached_settings = None;
    }
    Ok(report)
}

#[tauri::command]
pub fn backup_invoice_cloud_dialog(state: State<'_, AppState>) -> Result<Option<String>, String> {
    require_admin(&state)?;
    let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
    let default_name = format!("anda_invoice_cloud_backup_{}.json", timestamp);

    let save_target = rfd::FileDialog::new()
        .add_filter("Backup Cloud Invoice (*.json)", &["json"])
        .set_file_name(&default_name)
        .save_file();

    let target_path = match save_target {
        Some(p) => p,
        None => return Ok(None),
    };

    let counts = backup_invoice_cloud_to_path_inner(&state, &target_path)?;
    Ok(Some(format!(
        "Backup Database Cloud berhasil disimpan ke: {} ({} invoice, {} hold, {} katalog, {} rekening, {} aset).",
        target_path.display(),
        counts.invoices,
        counts.holds,
        counts.catalog_items,
        counts.bank_accounts,
        counts.assets
    )))
}

#[tauri::command]
pub fn restore_invoice_cloud_dialog(
    state: State<'_, AppState>,
    overwrite_settings: bool,
    overwrite_assets: bool,
) -> Result<Option<MigrationReport>, String> {
    require_admin(&state)?;
    let pick_target = rfd::FileDialog::new()
        .add_filter("Backup Cloud Invoice (*.json)", &["json"])
        .pick_file();

    let backup_path = match pick_target {
        Some(p) => p,
        None => return Ok(None),
    };

    restore_invoice_cloud_from_path_inner(
        &state,
        &backup_path,
        overwrite_settings,
        overwrite_assets,
    )
    .map(Some)
}

#[tauri::command]
pub fn get_invoice_cloud_settings(
    state: State<'_, AppState>,
) -> Result<CloudSettingsResponse, String> {
    get_invoice_cloud_settings_inner(&state)
}

#[tauri::command]
pub fn update_invoice_cloud_settings(
    state: State<'_, AppState>,
    payload: UpdateInvoiceSettingsInput,
) -> Result<CloudSettingsResponse, String> {
    update_invoice_cloud_settings_inner(&state, &payload)
}

#[tauri::command]
pub fn upload_invoice_cloud_asset(
    state: State<'_, AppState>,
    kind: String,
) -> Result<Option<CloudSettingsResponse>, String> {
    require_admin(&state)?;
    validate_asset_kind(&kind)?;
    let pick_target = rfd::FileDialog::new()
        .add_filter(
            "Gambar PNG / JPEG (*.png, *.jpg, *.jpeg)",
            &["png", "jpg", "jpeg"],
        )
        .pick_file();
    let Some(src_path) = pick_target else {
        return Ok(None);
    };
    upload_invoice_cloud_asset_file_inner(&state, &kind, &src_path).map(Some)
}

#[tauri::command]
pub fn clear_invoice_cloud_asset(
    state: State<'_, AppState>,
    kind: String,
) -> Result<CloudSettingsResponse, String> {
    clear_invoice_cloud_asset_inner(&state, &kind)
}

#[tauri::command]
pub fn invoice_cloud_list_users(
    state: State<'_, AppState>,
) -> Result<Vec<CloudUserProfile>, String> {
    invoice_cloud_list_users_inner(&state)
}

#[tauri::command]
pub fn invoice_cloud_create_user(
    state: State<'_, AppState>,
    payload: CreateUserInput,
) -> Result<CloudUserProfile, String> {
    invoice_cloud_create_user_inner(&state, &payload)
}

#[tauri::command]
pub fn invoice_cloud_delete_user(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    invoice_cloud_delete_user_inner(&state, id)
}

#[tauri::command]
pub fn invoice_cloud_change_pin(
    state: State<'_, AppState>,
    target_user_id: Option<i64>,
    current_pin: Option<String>,
    new_pin: String,
) -> Result<(), String> {
    invoice_cloud_change_pin_inner(&state, target_user_id, current_pin.as_deref(), &new_pin)
}
