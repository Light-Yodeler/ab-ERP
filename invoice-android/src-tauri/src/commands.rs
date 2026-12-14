use crate::pdf_bridge;
use crate::state::{AndroidAppState, PersistedCloudConfig};
use chrono::Datelike;
use invoice_core::cloud_client::InvoiceCloudClient;
use invoice_core::models::{
    CloudHealthResponse, CloudSettingsResponse, CloudUserProfile, CreateUserInput,
    InvoiceBankAccountInput, InvoiceBankAccountRow, InvoiceCatalogItemInput,
    InvoiceCatalogItemRow, InvoiceHoldInput, InvoiceHoldRow, InvoiceInput, InvoicePreviewInput,
    InvoiceRow, PaginatedInvoices, UpdateInvoiceSettingsInput,
};
use invoice_core::renderer::render_invoice_svg;
use std::path::{Path, PathBuf};
use tauri::State;

fn run_authed_with_token<T, F>(
    state: &AndroidAppState,
    op: F,
) -> Result<(T, Option<String>), String>
where
    F: FnOnce(&InvoiceCloudClient) -> Result<T, String>,
{
    let client = state.client()?;
    let used_token = client.token().map(|s| s.to_string());
    if used_token.is_none() {
        return Err("Sesi Cloud belum masuk. Silakan login terlebih dahulu.".to_string());
    }
    match op(&client) {
        Ok(val) => Ok((val, used_token)),
        Err(err) => {
            state.clear_session_if_unauthorized(&client);
            Err(err)
        }
    }
}

fn run_authed<T, F>(state: &AndroidAppState, op: F) -> Result<T, String>
where
    F: FnOnce(&InvoiceCloudClient) -> Result<T, String>,
{
    run_authed_with_token(state, op).map(|(val, _)| val)
}

fn ensure_settings(state: &AndroidAppState) -> Result<CloudSettingsResponse, String> {
    if let Some(cached) = state.cached_settings() {
        return Ok(cached);
    }
    get_invoice_settings_inner(state)
}

// ==========================================
// Config & Auth
// ==========================================

pub fn get_cloud_config_inner(state: &AndroidAppState) -> PersistedCloudConfig {
    state.config()
}

pub fn set_cloud_server_url_inner(state: &AndroidAppState, url: &str) -> Result<String, String> {
    state.save_server_url(url)
}

pub fn test_cloud_connection_inner(
    state: &AndroidAppState,
    url: Option<&str>,
) -> Result<CloudHealthResponse, String> {
    let client = match url {
        Some(raw) => InvoiceCloudClient::new(raw, None)?,
        None => state.client()?,
    };
    client.health()
}

pub fn restore_cloud_session_inner(state: &AndroidAppState) -> Result<CloudUserProfile, String> {
    run_authed(state, |client| client.me())
}

pub fn cloud_login_inner(
    state: &AndroidAppState,
    username: &str,
    pin: &str,
) -> Result<CloudUserProfile, String> {
    let clean_user = username.trim();
    if clean_user.is_empty() || pin.is_empty() {
        return Err("Username dan PIN wajib diisi.".to_string());
    }

    let base_url = state.client()?.base_url().to_string();
    let mut client = InvoiceCloudClient::new(base_url, None)?;
    let resp = client.login(clean_user, pin)?;

    state.save_session_token(Some(resp.token))?;
    Ok(resp.user)
}

pub fn cloud_logout_inner(state: &AndroidAppState) -> Result<(), String> {
    if let Ok(mut client) = state.client() {
        if client.token().is_some() {
            let _ = client.logout();
        }
    }
    state.save_session_token(None)?;
    Ok(())
}

pub fn cloud_change_pin_inner(
    state: &AndroidAppState,
    target_user_id: Option<i64>,
    current_pin: Option<&str>,
    new_pin: &str,
) -> Result<(), String> {
    run_authed(state, |client| {
        client.change_pin(target_user_id, current_pin, new_pin)
    })
}

pub fn cloud_list_users_inner(state: &AndroidAppState) -> Result<Vec<CloudUserProfile>, String> {
    run_authed(state, |client| client.list_users())
}

pub fn cloud_create_user_inner(
    state: &AndroidAppState,
    payload: &CreateUserInput,
) -> Result<CloudUserProfile, String> {
    run_authed(state, |client| client.create_user(payload))
}

pub fn cloud_delete_user_inner(state: &AndroidAppState, id: i64) -> Result<(), String> {
    run_authed(state, |client| client.delete_user(id))
}

#[tauri::command]
pub fn get_cloud_config(state: State<'_, AndroidAppState>) -> Result<PersistedCloudConfig, String> {
    Ok(get_cloud_config_inner(&state))
}

#[tauri::command(async)]
pub fn set_cloud_server_url(
    state: State<'_, AndroidAppState>,
    url: String,
) -> Result<String, String> {
    set_cloud_server_url_inner(&state, &url)
}

#[tauri::command(async)]
pub fn test_cloud_connection(
    state: State<'_, AndroidAppState>,
    url: Option<String>,
) -> Result<CloudHealthResponse, String> {
    test_cloud_connection_inner(&state, url.as_deref())
}

#[tauri::command(async)]
pub fn restore_cloud_session(
    state: State<'_, AndroidAppState>,
) -> Result<CloudUserProfile, String> {
    restore_cloud_session_inner(&state)
}

#[tauri::command(async)]
pub fn cloud_login(
    state: State<'_, AndroidAppState>,
    username: String,
    pin: String,
) -> Result<CloudUserProfile, String> {
    cloud_login_inner(&state, &username, &pin)
}

#[tauri::command(async)]
pub fn cloud_logout(state: State<'_, AndroidAppState>) -> Result<(), String> {
    cloud_logout_inner(&state)
}

#[tauri::command(async)]
pub fn cloud_change_pin(
    state: State<'_, AndroidAppState>,
    target_user_id: Option<i64>,
    current_pin: Option<String>,
    new_pin: String,
) -> Result<(), String> {
    cloud_change_pin_inner(&state, target_user_id, current_pin.as_deref(), &new_pin)
}

#[tauri::command(async)]
pub fn cloud_list_users(
    state: State<'_, AndroidAppState>,
) -> Result<Vec<CloudUserProfile>, String> {
    cloud_list_users_inner(&state)
}

#[tauri::command(async)]
pub fn cloud_create_user(
    state: State<'_, AndroidAppState>,
    payload: CreateUserInput,
) -> Result<CloudUserProfile, String> {
    cloud_create_user_inner(&state, &payload)
}

#[tauri::command(async)]
pub fn cloud_delete_user(state: State<'_, AndroidAppState>, id: i64) -> Result<(), String> {
    cloud_delete_user_inner(&state, id)
}

// ==========================================
// Invoices
// ==========================================

pub fn get_invoices_inner(
    state: &AndroidAppState,
    invoice_type: Option<&str>,
    status: Option<&str>,
    year: Option<&str>,
    search: Option<&str>,
    page: usize,
    page_size: usize,
) -> Result<PaginatedInvoices, String> {
    run_authed(state, |client| {
        client.get_invoices(invoice_type, status, year, search, page, page_size)
    })
}

pub fn get_invoice_detail_inner(state: &AndroidAppState, id: i64) -> Result<InvoiceRow, String> {
    run_authed(state, |client| client.get_invoice_detail(id))
}

pub fn get_invoice_years_inner(state: &AndroidAppState) -> Result<Vec<String>, String> {
    run_authed(state, |client| client.get_invoice_years())
}

pub fn get_next_invoice_no_inner(
    state: &AndroidAppState,
    invoice_type: &str,
    year: Option<i32>,
    month: Option<u32>,
) -> Result<String, String> {
    let now = chrono::Local::now().date_naive();
    let target_year = year.unwrap_or_else(|| now.year());
    let target_month = month.unwrap_or_else(|| now.month());
    run_authed(state, |client| {
        client.get_next_invoice_no(invoice_type, target_year, target_month)
    })
}

pub fn create_invoice_inner(
    state: &AndroidAppState,
    payload: &InvoiceInput,
) -> Result<InvoiceRow, String> {
    run_authed(state, |client| client.create_invoice(payload))
}

pub fn update_invoice_inner(
    state: &AndroidAppState,
    id: i64,
    payload: &InvoiceInput,
) -> Result<InvoiceRow, String> {
    run_authed(state, |client| client.update_invoice(id, payload))
}

pub fn set_invoice_status_inner(
    state: &AndroidAppState,
    id: i64,
    status: &str,
) -> Result<InvoiceRow, String> {
    run_authed(state, |client| client.set_invoice_status(id, status))
}

pub fn delete_invoice_inner(state: &AndroidAppState, id: i64) -> Result<(), String> {
    run_authed(state, |client| client.delete_invoice(id))
}

#[tauri::command(async)]
pub fn get_invoices(
    state: State<'_, AndroidAppState>,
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
        page.unwrap_or(1),
        page_size.unwrap_or(25),
    )
}

#[tauri::command(async)]
pub fn get_invoice_detail(
    state: State<'_, AndroidAppState>,
    id: i64,
) -> Result<InvoiceRow, String> {
    get_invoice_detail_inner(&state, id)
}

#[tauri::command(async)]
pub fn get_invoice_years(state: State<'_, AndroidAppState>) -> Result<Vec<String>, String> {
    get_invoice_years_inner(&state)
}

#[tauri::command(async)]
pub fn get_next_invoice_no(
    state: State<'_, AndroidAppState>,
    invoice_type: String,
    year: Option<i32>,
    month: Option<u32>,
) -> Result<String, String> {
    get_next_invoice_no_inner(&state, &invoice_type, year, month)
}

#[tauri::command(async)]
pub fn create_invoice(
    state: State<'_, AndroidAppState>,
    payload: InvoiceInput,
) -> Result<InvoiceRow, String> {
    create_invoice_inner(&state, &payload)
}

#[tauri::command(async)]
pub fn update_invoice(
    state: State<'_, AndroidAppState>,
    id: i64,
    payload: InvoiceInput,
) -> Result<InvoiceRow, String> {
    update_invoice_inner(&state, id, &payload)
}

#[tauri::command(async)]
pub fn set_invoice_status(
    state: State<'_, AndroidAppState>,
    id: i64,
    status: String,
) -> Result<InvoiceRow, String> {
    set_invoice_status_inner(&state, id, &status)
}

#[tauri::command(async)]
pub fn delete_invoice(state: State<'_, AndroidAppState>, id: i64) -> Result<(), String> {
    delete_invoice_inner(&state, id)
}

// ==========================================
// Holds / Catalog / Banks
// ==========================================

pub fn get_invoice_holds_inner(state: &AndroidAppState) -> Result<Vec<InvoiceHoldRow>, String> {
    run_authed(state, |client| client.get_holds())
}

pub fn save_invoice_hold_inner(
    state: &AndroidAppState,
    payload: &InvoiceHoldInput,
) -> Result<InvoiceHoldRow, String> {
    run_authed(state, |client| client.save_hold(payload))
}

pub fn delete_invoice_hold_inner(state: &AndroidAppState, id: i64) -> Result<(), String> {
    run_authed(state, |client| client.delete_hold(id))
}

pub fn get_invoice_catalog_items_inner(
    state: &AndroidAppState,
    item_type: Option<&str>,
) -> Result<Vec<InvoiceCatalogItemRow>, String> {
    run_authed(state, |client| client.get_catalog(item_type))
}

pub fn save_invoice_catalog_item_inner(
    state: &AndroidAppState,
    payload: &InvoiceCatalogItemInput,
) -> Result<InvoiceCatalogItemRow, String> {
    run_authed(state, |client| client.save_catalog_item(payload))
}

pub fn delete_invoice_catalog_item_inner(state: &AndroidAppState, id: i64) -> Result<(), String> {
    run_authed(state, |client| client.delete_catalog_item(id))
}

pub fn get_invoice_bank_accounts_inner(
    state: &AndroidAppState,
) -> Result<Vec<InvoiceBankAccountRow>, String> {
    run_authed(state, |client| client.get_banks())
}

pub fn save_invoice_bank_account_inner(
    state: &AndroidAppState,
    payload: &InvoiceBankAccountInput,
) -> Result<InvoiceBankAccountRow, String> {
    run_authed(state, |client| client.save_bank(payload))
}

pub fn delete_invoice_bank_account_inner(state: &AndroidAppState, id: i64) -> Result<(), String> {
    run_authed(state, |client| client.delete_bank(id))
}

#[tauri::command(async)]
pub fn get_invoice_holds(
    state: State<'_, AndroidAppState>,
) -> Result<Vec<InvoiceHoldRow>, String> {
    get_invoice_holds_inner(&state)
}

#[tauri::command(async)]
pub fn save_invoice_hold(
    state: State<'_, AndroidAppState>,
    payload: InvoiceHoldInput,
) -> Result<InvoiceHoldRow, String> {
    save_invoice_hold_inner(&state, &payload)
}

#[tauri::command(async)]
pub fn delete_invoice_hold(state: State<'_, AndroidAppState>, id: i64) -> Result<(), String> {
    delete_invoice_hold_inner(&state, id)
}

#[tauri::command(async)]
pub fn get_invoice_catalog_items(
    state: State<'_, AndroidAppState>,
    item_type: Option<String>,
) -> Result<Vec<InvoiceCatalogItemRow>, String> {
    get_invoice_catalog_items_inner(&state, item_type.as_deref())
}

#[tauri::command(async)]
pub fn save_invoice_catalog_item(
    state: State<'_, AndroidAppState>,
    payload: InvoiceCatalogItemInput,
) -> Result<InvoiceCatalogItemRow, String> {
    save_invoice_catalog_item_inner(&state, &payload)
}

#[tauri::command(async)]
pub fn delete_invoice_catalog_item(
    state: State<'_, AndroidAppState>,
    id: i64,
) -> Result<(), String> {
    delete_invoice_catalog_item_inner(&state, id)
}

#[tauri::command(async)]
pub fn get_invoice_bank_accounts(
    state: State<'_, AndroidAppState>,
) -> Result<Vec<InvoiceBankAccountRow>, String> {
    get_invoice_bank_accounts_inner(&state)
}

#[tauri::command(async)]
pub fn save_invoice_bank_account(
    state: State<'_, AndroidAppState>,
    payload: InvoiceBankAccountInput,
) -> Result<InvoiceBankAccountRow, String> {
    save_invoice_bank_account_inner(&state, &payload)
}

#[tauri::command(async)]
pub fn delete_invoice_bank_account(
    state: State<'_, AndroidAppState>,
    id: i64,
) -> Result<(), String> {
    delete_invoice_bank_account_inner(&state, id)
}

// ==========================================
// Settings & Assets
// ==========================================

pub fn get_invoice_settings_inner(
    state: &AndroidAppState,
) -> Result<CloudSettingsResponse, String> {
    let (settings, used_token) = run_authed_with_token(state, |client| client.get_settings())?;
    state.set_cached_settings_if_token_matches(used_token.as_deref(), settings.clone());
    Ok(settings)
}

pub fn update_invoice_settings_inner(
    state: &AndroidAppState,
    payload: &UpdateInvoiceSettingsInput,
) -> Result<CloudSettingsResponse, String> {
    let (settings, used_token) =
        run_authed_with_token(state, |client| client.update_settings(payload))?;
    state.set_cached_settings_if_token_matches(used_token.as_deref(), settings.clone());
    Ok(settings)
}

pub fn upload_invoice_asset_inner(
    state: &AndroidAppState,
    kind: &str,
    data_base64: &str,
) -> Result<CloudSettingsResponse, String> {
    let clean_kind = match kind.trim().to_ascii_lowercase().as_str() {
        "logo" => "logo",
        "signature" => "signature",
        _ => return Err("Jenis aset harus 'logo' atau 'signature'.".to_string()),
    };
    let (mime_type, clean_b64) = pdf_bridge::validate_image_upload(data_base64)?;
    let (settings, used_token) = run_authed_with_token(state, |client| {
        client.upload_asset(clean_kind, mime_type, &clean_b64)
    })?;
    state.set_cached_settings_if_token_matches(used_token.as_deref(), settings.clone());
    Ok(settings)
}

pub fn clear_invoice_asset_inner(
    state: &AndroidAppState,
    kind: &str,
) -> Result<CloudSettingsResponse, String> {
    let (settings, used_token) = run_authed_with_token(state, |client| client.delete_asset(kind))?;
    state.set_cached_settings_if_token_matches(used_token.as_deref(), settings.clone());
    Ok(settings)
}

#[tauri::command(async)]
pub fn get_invoice_settings(
    state: State<'_, AndroidAppState>,
) -> Result<CloudSettingsResponse, String> {
    get_invoice_settings_inner(&state)
}

#[tauri::command(async)]
pub fn update_invoice_settings(
    state: State<'_, AndroidAppState>,
    payload: UpdateInvoiceSettingsInput,
) -> Result<CloudSettingsResponse, String> {
    update_invoice_settings_inner(&state, &payload)
}

#[tauri::command(async)]
pub fn upload_invoice_asset(
    state: State<'_, AndroidAppState>,
    kind: String,
    data_base64: String,
) -> Result<CloudSettingsResponse, String> {
    upload_invoice_asset_inner(&state, &kind, &data_base64)
}

#[tauri::command(async)]
pub fn clear_invoice_asset(
    state: State<'_, AndroidAppState>,
    kind: String,
) -> Result<CloudSettingsResponse, String> {
    clear_invoice_asset_inner(&state, &kind)
}

// ==========================================
// Local SVG/PDF & Android Share
// ==========================================

pub fn preview_invoice_svg_inner(
    state: &AndroidAppState,
    payload: &InvoicePreviewInput,
) -> Result<String, String> {
    let settings = ensure_settings(state)?;
    let render_data = pdf_bridge::build_render_data(payload, &settings);
    Ok(render_invoice_svg(&render_data))
}

pub fn share_invoice_pdf_inner(
    state: &AndroidAppState,
    payload: &InvoicePreviewInput,
) -> Result<(PathBuf, String), String> {
    let settings = ensure_settings(state)?;
    pdf_bridge::render_pdf_to_temp_file(state.cache_dir(), payload, &settings)
}

pub fn save_invoice_pdf_to_dir_inner(
    state: &AndroidAppState,
    payload: &InvoicePreviewInput,
    target_dir: &Path,
) -> Result<PathBuf, String> {
    let (temp_path, file_name) = share_invoice_pdf_inner(state, payload)?;
    pdf_bridge::save_pdf_to_dir(&temp_path, target_dir, &file_name)
}

#[tauri::command(async)]
pub fn preview_invoice_svg(
    state: State<'_, AndroidAppState>,
    payload: InvoicePreviewInput,
) -> Result<String, String> {
    preview_invoice_svg_inner(&state, &payload)
}

#[tauri::command(async)]
pub fn save_invoice_pdf<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AndroidAppState>,
    payload: InvoicePreviewInput,
) -> Result<String, String> {
    let (temp_path, file_name) = share_invoice_pdf_inner(&state, &payload)?;
    pdf_bridge::save_pdf_to_downloads_file(&app, &temp_path, &file_name)
}

#[tauri::command(async)]
pub fn share_invoice_pdf<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AndroidAppState>,
    payload: InvoicePreviewInput,
) -> Result<String, String> {
    let (temp_path, file_name) = share_invoice_pdf_inner(&state, &payload)?;
    pdf_bridge::share_pdf_file(&app, &temp_path, &file_name)?;
    Ok(temp_path.to_string_lossy().to_string())
}
