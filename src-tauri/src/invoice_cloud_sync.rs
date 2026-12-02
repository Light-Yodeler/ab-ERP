use crate::db;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use invoice_core::models::{
    CloudSettingsResponse, CloudUserProfile, InvoiceBankAccountInput, InvoiceCatalogItemInput,
    InvoicePreviewInput, InvoiceRenderData, MigrationAssetRow, MigrationHoldRow, MigrationPayload,
};
use invoice_core::renderer::default_logo_data_uri;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const MAX_CLOUD_ASSET_BYTES: usize = 512_000;

const ALLOWED_LOGO_FILES: &[&str] = &["custom_logo.png", "custom_logo.jpg"];
const ALLOWED_SIGNATURE_FILES: &[&str] = &["custom_signature.png", "custom_signature.jpg"];
const ALLOWED_BUSINESS_SETTINGS: &[&str] = &["businessName", "businessAddress", "contactNumber"];

#[derive(Debug, Clone, Default)]
pub struct CloudSessionState {
    pub token: Option<String>,
    pub user: Option<CloudUserProfile>,
    pub cached_settings: Option<CloudSettingsResponse>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceCloudStatus {
    pub cloud_enabled: bool,
    pub cloud_url: String,
    pub cloud_connected: bool,
    pub cloud_user: Option<CloudUserProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalMigrationSummary {
    pub invoices_count: usize,
    pub holds_count: usize,
    pub catalog_items_count: usize,
    pub bank_accounts_count: usize,
    pub sequences_count: usize,
    pub users_count: usize,
    pub asset_warnings: Vec<String>,
}

/// Returns `true` when Invoice Cloud Mode is enabled in local settings (`invCloudEnabled`).
pub fn is_cloud_enabled(settings: &HashMap<String, String>) -> bool {
    settings
        .get("invCloudEnabled")
        .map(|v| {
            let clean = v.trim();
            clean == "1" || clean.eq_ignore_ascii_case("true")
        })
        .unwrap_or(false)
}

/// Returns the trimmed Invoice Cloud Worker URL from local settings (`invCloudUrl`).
pub fn cloud_url_from_settings(settings: &HashMap<String, String>) -> String {
    settings
        .get("invCloudUrl")
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .unwrap_or_default()
}

/// Validates a PNG/JPEG file against the 500 KB (512,000 byte) Cloud limit and returns `(mime_type, base64)`.
pub fn validate_cloud_image_file(path: &Path) -> Result<(&'static str, String), String> {
    let meta = fs::metadata(path)
        .map_err(|e| format!("Gagal membaca metadata berkas gambar: {}", e))?;
    if !meta.is_file() {
        return Err("Jalur yang dipilih bukan berkas yang valid.".to_string());
    }
    if meta.len() == 0 {
        return Err("Berkas gambar tidak boleh kosong.".to_string());
    }
    if meta.len() > MAX_CLOUD_ASSET_BYTES as u64 {
        return Err(
            "Ukuran berkas gambar melebihi batas maksimum 500 KB (512.000 byte) untuk Cloud. Perkecil gambar terlebih dahulu."
                .to_string(),
        );
    }

    let bytes =
        fs::read(path).map_err(|e| format!("Gagal membaca berkas gambar: {}", e))?;
    if bytes.is_empty() {
        return Err("Berkas gambar tidak boleh kosong.".to_string());
    }
    if bytes.len() > MAX_CLOUD_ASSET_BYTES {
        return Err(
            "Ukuran berkas gambar melebihi batas maksimum 500 KB (512.000 byte) untuk Cloud. Perkecil gambar terlebih dahulu."
                .to_string(),
        );
    }

    let mime_type = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        "image/jpeg"
    } else {
        return Err("Format gambar tidak didukung. Unggah berkas PNG atau JPEG yang valid.".to_string());
    };

    Ok((mime_type, BASE64.encode(&bytes)))
}

fn collect_local_cloud_assets(
    settings: &HashMap<String, String>,
    cert_assets_dir: &Path,
) -> (Vec<MigrationAssetRow>, Vec<String>) {
    let mut assets = Vec::new();
    let mut warnings = Vec::new();

    let specs = [
        ("logo", "certLogoFile", ALLOWED_LOGO_FILES),
        ("signature", "certSignatureFile", ALLOWED_SIGNATURE_FILES),
    ];

    for (kind, setting_key, allowed) in specs {
        let Some(raw_name) = settings.get(setting_key).map(String::as_str) else {
            continue;
        };
        let filename = raw_name.trim();
        if filename.is_empty() {
            continue;
        }
        if !allowed.contains(&filename) {
            warnings.push(format!(
                "Aset '{}' ({}) tidak berada dalam daftar yang diizinkan dan dilewati.",
                kind, filename
            ));
            continue;
        }

        let file_path = cert_assets_dir.join(filename);
        if !file_path.exists() {
            warnings.push(format!(
                "Berkas aset '{}' ({}) tidak ditemukan di disk dan dilewati.",
                kind, filename
            ));
            continue;
        }

        match validate_cloud_image_file(&file_path) {
            Ok((mime_type, data_base64)) => {
                assets.push(MigrationAssetRow {
                    asset_key: kind.to_string(),
                    mime_type: mime_type.to_string(),
                    data_base64,
                });
            }
            Err(err) => {
                warnings.push(format!("Aset '{}' ({}) dilewati: {}", kind, filename, err));
            }
        }
    }

    (assets, warnings)
}

fn extract_migration_settings(settings: &HashMap<String, String>) -> HashMap<String, String> {
    settings
        .iter()
        .filter(|(k, _)| {
            let key = k.as_str();
            ALLOWED_BUSINESS_SETTINGS.contains(&key)
                || (key.starts_with("inv")
                    && key != "invCloudEnabled"
                    && key != "invCloudUrl")
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Summarizes local invoice-scoped records and validates custom image assets before Cloud migration.
pub fn build_local_migration_summary(
    conn: &Connection,
    cert_assets_dir: &Path,
) -> Result<LocalMigrationSummary, String> {
    let invoices_count = conn
        .query_row("SELECT COUNT(*) FROM invoices", [], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("Gagal menghitung invoice lokal: {}", e))?
        .max(0) as usize;
    let holds_count = conn
        .query_row("SELECT COUNT(*) FROM invoice_holds", [], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("Gagal menghitung invoice hold lokal: {}", e))?
        .max(0) as usize;
    let catalog_items_count = conn
        .query_row("SELECT COUNT(*) FROM invoice_catalog_items", [], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("Gagal menghitung katalog item lokal: {}", e))?
        .max(0) as usize;
    let bank_accounts_count = conn
        .query_row("SELECT COUNT(*) FROM invoice_bank_accounts", [], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("Gagal menghitung rekening bank lokal: {}", e))?
        .max(0) as usize;
    let sequences_count = conn
        .query_row("SELECT COUNT(*) FROM invoice_sequences", [], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("Gagal menghitung urutan nomor invoice lokal: {}", e))?
        .max(0) as usize;
    let users_count = conn
        .query_row("SELECT COUNT(*) FROM users", [], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("Gagal menghitung akun pengguna lokal: {}", e))?
        .max(0) as usize;

    let settings = db::get_settings(conn)?;
    let (_, asset_warnings) = collect_local_cloud_assets(&settings, cert_assets_dir);

    Ok(LocalMigrationSummary {
        invoices_count,
        holds_count,
        catalog_items_count,
        bank_accounts_count,
        sequences_count,
        users_count,
        asset_warnings,
    })
}

/// Builds an isolated `MigrationPayload` containing only invoice tables, users, invoice/business settings, and valid <= 500 KB assets.
pub fn build_local_migration_payload(
    conn: &Connection,
    cert_assets_dir: &Path,
    overwrite_settings: bool,
    overwrite_assets: bool,
) -> Result<(MigrationPayload, Vec<String>), String> {
    let raw_settings = db::get_settings(conn)?;
    let settings = extract_migration_settings(&raw_settings);
    let (assets, warnings) = collect_local_cloud_assets(&raw_settings, cert_assets_dir);

    let users = db::export_all_users_with_hashes(conn)?;
    let sequences = db::export_all_invoice_sequences(conn)?;
    let invoices = db::export_all_local_invoices_with_items(conn)?;

    let holds = db::get_invoice_holds(conn)?
        .into_iter()
        .map(MigrationHoldRow::from)
        .collect();

    let catalog_items = db::get_invoice_catalog_items(conn, None)?
        .into_iter()
        .map(|row| InvoiceCatalogItemInput {
            id: None,
            item_type: row.item_type,
            name: row.name,
            unit_price: row.unit_price,
        })
        .collect();

    let bank_accounts = db::get_invoice_bank_accounts(conn)?
        .into_iter()
        .map(|row| InvoiceBankAccountInput {
            id: None,
            bank_name: row.bank_name,
            account_name: row.account_name,
            account_number: row.account_number,
            is_default: row.is_default,
        })
        .collect();

    let payload = MigrationPayload {
        users,
        settings,
        assets,
        catalog_items,
        bank_accounts,
        sequences,
        invoices,
        holds,
        overwrite_settings,
        overwrite_assets,
    };

    Ok((payload, warnings))
}

/// Builds `InvoiceRenderData` using Cloud business profile, invoice defaults, and Cloud assets (falling back to the bundled default logo).
pub fn build_render_data_with_cloud(
    input: &InvoicePreviewInput,
    cloud_settings: &CloudSettingsResponse,
) -> InvoiceRenderData {
    let settings_map = cloud_settings.to_settings_map();
    let logo_uri = if cloud_settings.logo_data_uri.trim().is_empty() {
        default_logo_data_uri()
    } else {
        cloud_settings.logo_data_uri.clone()
    };
    InvoiceRenderData::from_preview_input_with_assets(
        input,
        &settings_map,
        logo_uri,
        cloud_settings.signature_data_uri.clone(),
    )
}
